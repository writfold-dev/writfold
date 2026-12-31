//! Concurrent tool execution across independent agents (#919).
//!
//! Calls of different agents run concurrently up to [`MAX_RUNNING`] whenever
//! their effects do not conflict on the same work tree or knowledge base.
//! Results are applied and journaled strictly in return order on the session's
//! thread, so a replay reproduces the exact same session.
use super::aside::{Aside, told};
use super::{Driver, Ports, compose, missing};
use crate::{
    engine::{AtStart, Engine, Tree},
    event::{Command, Event, View},
    id::CallId,
    port::Asked,
    site::Site,
    tool::{Allowed, Call, Outcome, ResultClass, failed},
};

mod recheck;
mod scoped;
mod state;

pub(super) use state::Running;
use state::{ActiveCall, CallSpec, MAX_RUNNING, classify};

impl Driver {
    /// Retry any commands held while an earlier writer was running.
    pub(super) fn retry_held(
        &mut self,
        engine: &Engine,
        ports: &mut Ports<'_>,
        shown: &mut Vec<View>,
    ) {
        let held = std::mem::take(&mut self.held);
        if self.running.is_empty() {
            for command in held {
                self.carry_out(command, engine, ports, shown);
            }
        } else {
            for command in held {
                self.carry_live(command, engine, ports, shown);
            }
        }
    }

    /// Drain streaming rows and completed background calls into the engine/queue.
    pub(super) fn drain_tool_events(
        &mut self,
        engine: &mut Engine,
        ports: &mut Ports<'_>,
        (mut aside, shown): (Option<&mut Aside<'_>>, &mut Vec<View>),
    ) -> bool {
        self.flights.drain_tools();
        let mut did = false;
        for row in self.flights.take_tool_rows() {
            self.apply_live(row, engine, ports, (aside.as_deref_mut(), shown));
            did = true;
        }
        while let Some((call_id, outcome, class)) = self.flights.take_tool_done() {
            finish_completed(self, (call_id, outcome, class), aside.as_deref_mut());
            did = true;
        }
        did
    }

    /// Apply one event on the driver thread, routing commands through
    /// `carry_live` when tool calls are active or `carry_out` when none are.
    pub(super) fn apply_live(
        &mut self,
        event: Event,
        engine: &mut Engine,
        ports: &mut Ports<'_>,
        (aside, kept): (Option<&mut Aside<'_>>, &mut Vec<View>),
    ) {
        let event = if self.running.is_empty() {
            told(event, ports.tools)
        } else {
            self.beside_tick(told(event, ports.tools))
        };
        let mut shown = Vec::new();
        self.note(&event, ports.journal.as_deref_mut(), &mut shown);
        for command in engine.step(event) {
            if self.running.is_empty() {
                self.carry_out(command, engine, ports, &mut shown);
            } else {
                self.carry_live(command, engine, ports, &mut shown);
            }
        }
        if !engine.compacting() {
            self.digest = None;
        }
        self.flights.withdraw(engine, ports.model);
        match aside {
            Some(aside) if !self.running.is_empty() => (aside.show)(shown),
            _ => kept.append(&mut shown),
        }
    }

    /// Carry out commands while one or more tool calls are running (#919).
    pub(super) fn carry_live(
        &mut self,
        command: Command,
        engine: &Engine,
        ports: &mut Ports<'_>,
        shown: &mut Vec<View>,
    ) {
        match command {
            Command::Show(_)
            | Command::Release(_)
            | Command::Count { .. }
            | Command::Request { .. }
            | Command::Use { .. }
            | Command::Grants { .. }
            | Command::Ask { .. }
            | Command::Dispatch { .. }
            | Command::Cancel { .. }
            | Command::StopTask { .. }
            | Command::MailFate { .. } => self.carry_out(command, engine, ports, shown),
            Command::Consult {
                agent,
                site: site @ (Site::MailSend | Site::MailDeliver),
                consult,
                call: None,
                ..
            } => {
                let verdict = ports.policy.consult(Asked {
                    site,
                    agent,
                    call: None,
                    outcome: None,
                    said: None,
                });
                if verdict.decision == writfold_core::guard::Decision::Pass
                    || !self.running.any_writer()
                {
                    self.push(Event::Verdict {
                        agent,
                        site,
                        consult,
                        call: None,
                        verdict,
                    });
                } else {
                    self.held.push(command);
                }
            }
            Command::Consult { agent, site, .. } => {
                let tree = engine.tree_of(agent).unwrap_or(Tree::Shared);
                if !self.running.blocks_consult(tree, site) {
                    self.carry_out(command, engine, ports, shown);
                } else {
                    self.held.push(command);
                }
            }
            Command::Cut { .. }
            | Command::Weigh { .. }
            | Command::Digest { .. }
            | Command::Rewind { .. }
            | Command::Tree { .. }
            | Command::HeldIn
            | Command::Work(..)
            | Command::Seal { .. }
            | Command::Settle { .. }
            | Command::Loaded { .. } => self.held.push(command),
        }
    }

    /// Find and start the first eligible waiting call from `self.runs`.
    pub(super) fn start_eligible(
        &mut self,
        engine: &mut Engine,
        ports: &mut Ports<'_>,
        (mut aside, shown): (Option<&mut Aside<'_>>, &mut Vec<View>),
    ) -> bool {
        let total = self.runs.len();
        let mut earlier_blocked = Vec::new();
        for idx in 0..total {
            let Some(call) = self.runs.remove(idx) else {
                break;
            };
            match prepare_candidate(self, call, engine, ports, shown, &earlier_blocked) {
                Prepared::Blocked(call, spec) => {
                    if let Some(spec) = spec {
                        earlier_blocked.push(spec);
                    }
                    self.runs.insert(idx, call);
                }
                Prepared::Handled => return true,
                Prepared::Ready(call, allowed, spec) => {
                    launch_prepared(
                        self,
                        (call, allowed, spec),
                        engine,
                        ports,
                        (aside.as_deref_mut(), shown),
                    );
                    return true;
                }
            }
        }
        false
    }
}

fn finish_completed(
    driver: &mut Driver,
    (call_id, mut outcome, class): (CallId, Outcome, ResultClass),
    aside: Option<&mut Aside<'_>>,
) {
    let active = driver.running.finish(call_id);
    if active.as_ref().is_some_and(|a| a.cancelled) {
        return;
    }
    if let Some(active) = active
        && let Some(note) = driver.notes.remove(&active.call.agent)
    {
        outcome.text = format!("note: {note}\n{}", outcome.text);
    }
    driver.classes.insert(call_id, class);
    driver.stamp(aside);
    driver.push(Event::ToolReturned {
        call: call_id,
        outcome,
    });
}

fn apply_starting(
    driver: &mut Driver,
    call: &Call,
    engine: &mut Engine,
    ports: &mut Ports<'_>,
    shown: &mut Vec<View>,
) {
    let starting = Event::Starting {
        agent: call.agent,
        call: call.id,
    };
    driver.note(&starting, ports.journal.as_deref_mut(), shown);
    for command in engine.step(starting) {
        if driver.running.is_empty() {
            driver.carry_out(command, engine, ports, shown);
        } else {
            driver.carry_live(command, engine, ports, shown);
        }
    }
}

enum Prepared {
    Ready(Call, Allowed, CallSpec),
    Handled,
    Blocked(Call, Option<CallSpec>),
}

fn prepare_candidate(
    driver: &mut Driver,
    call: Call,
    engine: &mut Engine,
    ports: &mut Ports<'_>,
    shown: &mut Vec<View>,
    earlier_blocked: &[CallSpec],
) -> Prepared {
    if driver.running.len() >= MAX_RUNNING {
        return Prepared::Blocked(call, None);
    }
    if call.tool == "compose" && (!driver.running.is_empty() || !earlier_blocked.is_empty()) {
        return Prepared::Blocked(call, None);
    }
    if let Some(pending) = driver.stamps.remove(&call.id) {
        crate::engine::recheck::attach_policy_stamps(engine, call.agent, call.id, pending);
    }
    let prelim_allowed = crate::engine::recheck::preview_allowed(engine, &call);
    let prelim_spec = classify(&call, &prelim_allowed, engine);
    if !driver
        .running
        .can_start_after(&prelim_spec, earlier_blocked)
    {
        return Prepared::Blocked(call, Some(prelim_spec));
    }
    if engine.passed_by_session(&call) {
        apply_starting(driver, &call, engine, ports, shown);
        if !engine.is_running(call.agent, call.id) {
            return Prepared::Handled;
        }
    }
    let Some(decision) = recheck::recheck_before_start(driver, &call, engine, ports, shown) else {
        return Prepared::Handled;
    };
    match decision {
        AtStart::Start(allowed) => {
            let spec = classify(&call, &allowed, engine);
            if !driver.running.can_start_after(&spec, earlier_blocked) {
                return Prepared::Blocked(call, Some(spec));
            }
            Prepared::Ready(call, allowed, spec)
        }
        AtStart::Ask => {
            apply_starting(driver, &call, engine, ports, shown);
            Prepared::Handled
        }
        AtStart::Refuse(why) => {
            driver.push(Event::ToolReturned {
                call: call.id,
                outcome: failed(why),
            });
            Prepared::Handled
        }
    }
}

fn record_intent(
    driver: &mut Driver,
    call: &Call,
    allowed: &Allowed,
    engine: &Engine,
    ports: &mut Ports<'_>,
) -> bool {
    if let Some(journal) = ports.journal.as_deref_mut()
        && let Err(why) = journal.intent(call, allowed)
    {
        let text = format!("not run: its intent could not be journaled: {why}");
        driver.push(Event::ToolReturned {
            call: call.id,
            outcome: failed(text),
        });
        return false;
    }
    ports.tools.record_call(
        call.agent,
        call.id,
        crate::engine::local_call_of(engine, call.id),
    );
    true
}

fn push_sync_result(
    driver: &mut Driver,
    call: &Call,
    (mut outcome, class): (Outcome, ResultClass),
    aside: Option<&mut Aside<'_>>,
) {
    if let Some(note) = driver.notes.remove(&call.agent) {
        outcome.text = format!("note: {note}\n{}", outcome.text);
    }
    driver.classes.insert(call.id, class);
    driver.stamp(aside);
    driver.push(Event::ToolReturned {
        call: call.id,
        outcome,
    });
}

fn launch_prepared(
    driver: &mut Driver,
    (call, allowed, spec): (Call, Allowed, CallSpec),
    engine: &mut Engine,
    ports: &mut Ports<'_>,
    (mut aside, shown): (Option<&mut Aside<'_>>, &mut Vec<View>),
) {
    if !record_intent(driver, &call, &allowed, engine, ports) {
        return;
    }
    if call.tool == "compose" {
        let done = match ports.tools.start_compose(&call, &allowed) {
            Some(script) => compose::run_compose(
                driver,
                &call,
                script,
                engine,
                ports,
                (aside.as_deref_mut(), shown),
            ),
            None => (missing(&call), ResultClass::OtherError),
        };
        push_sync_result(driver, &call, done, aside);
        return;
    }
    let Some(tool) = ports
        .tools
        .find(&call.tool)
        .filter(|t| t.kind() == call.kind)
    else {
        push_sync_result(
            driver,
            &call,
            (missing(&call), ResultClass::OtherError),
            aside,
        );
        return;
    };
    let wake = aside.as_ref().map(|a| a.wake.clone());
    let post = driver.flights.tool_post(wake);
    if ports.tools.start_call(call.clone(), allowed.clone(), post) {
        driver.running.insert(ActiveCall {
            call,
            spec,
            cancelled: false,
        });
        return;
    }
    scoped::run_scoped(
        driver,
        (tool, call, allowed, spec),
        engine,
        ports,
        (aside, shown),
    );
}
