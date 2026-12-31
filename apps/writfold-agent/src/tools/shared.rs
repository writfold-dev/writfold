//! `Arc`-backed [`CoreTools`] wrapper for non-blocking concurrent tool
//! execution on `writfold-agent`'s supervised Tokio blocking pool (#919).
//!
//! Every task is spawned via [`crate::runtime::spawn_blocking`] (owned by a
//! [`tokio::task::JoinSet`]; zero detached `JoinHandle`s, `TAU-A020`).
use super::{CoreTools, failed};
use std::ops::Deref;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use writfold_harness::{
    id::{AgentId, CallId},
    port::{Grown, LookAnswer, LookScript, ToolPost, Tools},
    tool::{Allowed, Call, ResultClass, Tool},
};

/// Shared handle to [`CoreTools`] that executes eligible tool calls
/// concurrently on Tokio's blocking pool via [`Tools::start_call`].
#[derive(Clone)]
pub(crate) struct SharedTools(Arc<CoreTools>);

impl SharedTools {
    pub(crate) fn new(tools: CoreTools) -> Self {
        Self(Arc::new(tools))
    }
}

impl Deref for SharedTools {
    type Target = CoreTools;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

struct CompletionGuard {
    call: CallId,
    post: ToolPost,
    sent: bool,
}

impl Drop for CompletionGuard {
    fn drop(&mut self) {
        if !self.sent {
            self.post.done(
                self.call,
                failed("the tool failed unexpectedly".into()),
                ResultClass::OtherError,
            );
        }
    }
}

impl Tools for SharedTools {
    fn find(&self, name: &str) -> Option<&dyn Tool> {
        self.0.find(name)
    }

    fn start_call(&self, call: Call, allowed: Allowed, post: ToolPost) -> bool {
        let Some(kind) = self.0.find(&call.tool).map(Tool::kind) else {
            return false;
        };
        if kind != call.kind {
            return false;
        }
        let tools = Arc::clone(&self.0);
        crate::runtime::spawn_blocking(move || {
            let mut guard = CompletionGuard {
                call: call.id,
                post,
                sent: false,
            };
            let result = catch_unwind(AssertUnwindSafe(|| {
                let Some(tool) = tools.find(&call.tool) else {
                    return (
                        failed(format!("no tool named {}", call.tool)),
                        ResultClass::OtherError,
                    );
                };
                let mut row = |chunk: &str| {
                    guard.post.row(call.id, chunk.to_owned());
                };
                tools.ready(&mut row);
                writfold_harness::tool::perform_classified(
                    tool,
                    &call,
                    (&allowed, tools.places()),
                    &mut row,
                )
            }));
            let (outcome, class) = result.unwrap_or_else(|_| {
                (
                    failed("the tool failed unexpectedly".into()),
                    ResultClass::OtherError,
                )
            });
            guard.sent = true;
            guard.post.done(call.id, outcome, class);
        })
    }

    fn places(&self) -> &dyn writfold_harness::wants::Places {
        self.0.places()
    }

    fn ready(&self, say: &mut dyn FnMut(&str)) {
        self.0.ready(say);
    }

    fn grow(&self, agent: AgentId, number: u64) -> Grown {
        self.0.grow(agent, number)
    }

    fn needs_network(&self, agent: AgentId, tool: &str, subject: &str) -> bool {
        self.0.needs_network(agent, tool, subject)
    }

    fn notices(&self) -> Vec<String> {
        self.0.notices()
    }

    fn held_in(&self) {
        self.0.held_in();
    }

    fn mode(&self, shown: &writfold_harness::event::ModeShown) {
        self.0.mode(shown);
    }

    fn forgot(&self) {
        self.0.forgot();
    }

    fn work(&self, folders: &[String]) {
        self.0.work(folders);
    }

    fn shown(&self, folders: &[String]) {
        self.0.shown(folders);
    }

    fn lost_work(&self) -> Vec<String> {
        self.0.lost_work()
    }

    fn shows(
        &self,
        agent: AgentId,
        tool: &str,
        call: (&str, &str),
    ) -> Vec<writfold_harness::event::Shown> {
        self.0.shows(agent, tool, call)
    }

    fn plans(
        &self,
        agent: AgentId,
        tool: &str,
        args: &str,
    ) -> Option<writfold_harness::event::PlannedCommit> {
        self.0.plans(agent, tool, args)
    }

    fn seal(&self, agent: AgentId) -> String {
        self.0.seal(agent)
    }

    fn stop_task(&self, id: u64) {
        self.0.stop_task(id);
    }

    fn addressed(&self, agent: AgentId, parent: Option<AgentId>, address: &str) {
        self.0.addressed(agent, parent, address);
    }

    fn record_call(&self, agent: AgentId, call: CallId, local: u64) {
        self.0.record_call(agent, call, local);
    }

    fn start_compose(&self, call: &Call, allowed: &Allowed) -> Option<Box<dyn LookScript>> {
        self.0.start_compose(call, allowed)
    }

    fn run_compose_look(&self, call: &Call, allowed: &Allowed) -> LookAnswer {
        self.0.run_compose_look(call, allowed)
    }
}
