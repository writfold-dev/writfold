//! Scoped-thread fallback for concurrent tool execution when the host's
//! [`crate::port::Tools`] is stack-borrowed (`start_call` returns `false`, #919).
use super::super::aside::Aside;
use super::super::flights::{Came, Post};
use super::super::{Driver, Ports, missing};
use super::{ActiveCall, CallSpec, Prepared, finish_completed, prepare_candidate, record_intent};
use crate::{
    engine::Engine,
    event::{Event, View},
    id::CallId,
    tool::{Allowed, Call, ResultClass, Tool, failed},
};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::thread::ScopedJoinHandle;

struct ScopedGuard {
    call: CallId,
    post: Post,
    sent: bool,
}

impl Drop for ScopedGuard {
    fn drop(&mut self) {
        if !self.sent {
            self.post.send(Came::ToolDone {
                call: self.call,
                outcome: failed("the tool failed unexpectedly".into()),
                class: ResultClass::OtherError,
            });
        }
    }
}

fn spawn_on_scope<'scope, 'env>(
    scope: &'scope std::thread::Scope<'scope, 'env>,
    tools: &'env dyn crate::port::Tools,
    tool: &'env dyn Tool,
    call: Call,
    allowed: Allowed,
    post: Post,
) -> ScopedJoinHandle<'scope, ()> {
    scope.spawn(move || {
        let mut guard = ScopedGuard {
            call: call.id,
            post,
            sent: false,
        };
        let result = catch_unwind(AssertUnwindSafe(|| {
            let mut row = |chunk: &str| {
                let event = Event::ToolOutput {
                    call: call.id,
                    chunk: chunk.to_owned(),
                };
                guard.post.send(Came::Row(event));
            };
            tools.ready(&mut row);
            crate::tool::perform_classified(tool, &call, (&allowed, tools.places()), &mut row)
        }));
        let (outcome, class) = result.unwrap_or_else(|_| {
            (
                failed("the tool failed unexpectedly".into()),
                ResultClass::OtherError,
            )
        });
        guard.sent = true;
        guard.post.send(Came::ToolDone {
            call: call.id,
            outcome,
            class,
        });
    })
}

fn flush_views(views: Vec<View>, aside: &mut Option<&mut Aside<'_>>, shown: &mut Vec<View>) {
    if views.is_empty() {
        return;
    }
    match aside.as_deref_mut() {
        Some(aside) => (aside.show)(views),
        None => shown.extend(views),
    }
}

fn spawn_more_scoped<'scope, 'env>(
    scope: &'scope std::thread::Scope<'scope, 'env>,
    driver: &mut Driver,
    engine: &mut Engine,
    ports: &mut Ports<'env>,
    (aside, shown): (&mut Option<&mut Aside<'_>>, &mut Vec<View>),
    handles: &mut Vec<ScopedJoinHandle<'scope, ()>>,
) -> bool {
    let mut started = false;
    let total = driver.runs.len();
    let mut idx = 0;
    for _ in 0..total {
        let Some(call) = driver.runs.remove(idx) else {
            break;
        };
        let mut local = Vec::new();
        match prepare_candidate(driver, call, engine, ports, &mut local) {
            Prepared::Blocked(call) => {
                flush_views(local, aside, shown);
                driver.runs.insert(idx, call);
                idx = idx.saturating_add(1);
            }
            Prepared::Handled => {
                flush_views(local, aside, shown);
                started = true;
            }
            Prepared::Ready(call, allowed, spec) => {
                flush_views(local, aside, shown);
                launch_scoped_item(
                    scope,
                    driver,
                    (call, allowed, spec),
                    engine,
                    ports,
                    aside,
                    handles,
                );
                started = true;
            }
        }
    }
    started
}

fn launch_scoped_item<'scope, 'env>(
    scope: &'scope std::thread::Scope<'scope, 'env>,
    driver: &mut Driver,
    (call, allowed, spec): (Call, Allowed, CallSpec),
    engine: &Engine,
    ports: &mut Ports<'env>,
    aside: &Option<&mut Aside<'_>>,
    handles: &mut Vec<ScopedJoinHandle<'scope, ()>>,
) {
    if !record_intent(driver, &call, &allowed, engine, ports) {
        return;
    }
    let Some(tool) = ports
        .tools
        .find(&call.tool)
        .filter(|t| t.kind() == call.kind)
    else {
        driver.push(Event::ToolReturned {
            call: call.id,
            outcome: missing(&call),
        });
        return;
    };
    let wake = aside.as_ref().map(|a| a.wake.clone());
    let post = driver.flights.post(wake);
    driver.running.insert(ActiveCall {
        call: call.clone(),
        tree: spec.tree,
        writes_tree: spec.writes_tree,
        writes_kb: spec.writes_kb,
        uncontained: spec.uncontained,
        cancelled: false,
    });
    handles.push(spawn_on_scope(
        scope,
        ports.tools,
        tool,
        call,
        allowed,
        post,
    ));
}

pub(super) fn run_scoped<'env>(
    driver: &mut Driver,
    (first_tool, first_call, first_allowed, first_spec): (&'env dyn Tool, Call, Allowed, CallSpec),
    engine: &mut Engine,
    ports: &mut Ports<'env>,
    (mut aside, shown): (Option<&mut Aside<'_>>, &mut Vec<View>),
) {
    std::thread::scope(|scope| {
        let wake = aside.as_ref().map(|a| a.wake.clone());
        let post = driver.flights.post(wake);
        driver.running.insert(ActiveCall {
            call: first_call.clone(),
            tree: first_spec.tree,
            writes_tree: first_spec.writes_tree,
            writes_kb: first_spec.writes_kb,
            uncontained: first_spec.uncontained,
            cancelled: false,
        });
        let mut handles = vec![spawn_on_scope(
            scope,
            ports.tools,
            first_tool,
            first_call,
            first_allowed,
            post,
        )];
        attend_scoped(
            scope,
            driver,
            engine,
            ports,
            (&mut aside, shown),
            &mut handles,
        );
        for handle in handles {
            let _ = handle.join();
        }
    });
}

fn attend_scoped<'scope, 'env>(
    scope: &'scope std::thread::Scope<'scope, 'env>,
    driver: &mut Driver,
    engine: &mut Engine,
    ports: &mut Ports<'env>,
    (aside, shown): (&mut Option<&mut Aside<'_>>, &mut Vec<View>),
    handles: &mut Vec<ScopedJoinHandle<'scope, ()>>,
) {
    loop {
        if step_scoped(scope, driver, engine, ports, (aside, shown), handles) {
            if driver.running.is_empty() {
                return;
            }
            continue;
        }
        if driver.running.is_empty() {
            return;
        }
        match aside.as_deref_mut() {
            Some(aside) => {
                let due = driver.due(engine);
                let heard = (aside.heard)(due);
                driver.heard(heard, aside);
            }
            None => driver.flights.wait(),
        }
    }
}

fn step_scoped<'scope, 'env>(
    scope: &'scope std::thread::Scope<'scope, 'env>,
    driver: &mut Driver,
    engine: &mut Engine,
    ports: &mut Ports<'env>,
    (aside, shown): (&mut Option<&mut Aside<'_>>, &mut Vec<View>),
    handles: &mut Vec<ScopedJoinHandle<'scope, ()>>,
) -> bool {
    driver.flights.drain_tools();
    let mut did = false;
    for row in driver.flights.take_tool_rows() {
        driver.apply_live(row, engine, ports, (aside.as_deref_mut(), shown));
        did = true;
    }
    while let Some((call_id, outcome, class)) = driver.flights.take_tool_done() {
        finish_completed(driver, (call_id, outcome, class), aside.as_deref_mut());
        did = true;
    }
    if driver.running.is_empty() {
        return did;
    }
    if !driver.held.is_empty() {
        let before = driver.held.len();
        let mut local = Vec::new();
        driver.retry_held(engine, ports, &mut local);
        flush_views(local, aside, shown);
        did |= driver.held.len() != before;
    }
    if driver.queue.is_empty()
        && !driver.yielded
        && driver.land(ports, (true, aside.as_deref_mut()))
    {
        did = true;
    }
    while !matches!(driver.queue.front(), None | Some(Event::Interrupt { .. })) {
        let Some(event) = driver.queue.pop_front() else {
            break;
        };
        driver.apply_live(event, engine, ports, (aside.as_deref_mut(), shown));
        did = true;
    }
    let stopped = matches!(driver.queue.front(), Some(Event::Interrupt { .. }));
    if !stopped && !driver.yielded {
        did |= spawn_more_scoped(scope, driver, engine, ports, (aside, shown), handles);
        let wake = aside.as_ref().map(|a| a.wake.clone());
        did |= driver.launch(ports, (true, wake));
    }
    did
}
