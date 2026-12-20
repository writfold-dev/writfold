//! The post-tool site's report of the files a shell call wrote (#748).
use super::{CorePolicy, Value, site_event};
use writfold_harness::tool::{Call, Kind, Outcome};

impl CorePolicy {
    /// A shell call that returned: the files the harness attributed to it
    /// that a write rule takes and nothing judged are reported as the hook
    /// site reports them (#748); never a refusal, never added to context.
    pub(super) fn shell_written(&mut self, agent: u32, call: &Call, outcome: Option<&Outcome>) {
        let Some((from, wrote)) = (call.kind == Kind::Shell)
            .then(|| self.seen.shell_taken(call.id))
            .flatten()
        else {
            return;
        };
        let mut input = site_event::of(self, agent, call, outcome).canonical();
        input.insert("tool_use_id".into(), Value::from(call.id.0.to_string()));
        let cwd = self.cwd_of(agent);
        let now = self.now();
        // The ledger line and the log entry are the report; the text is the
        // hook's stderr line, and a terminal UI has no stderr to give it.
        writfold_kb::guard::after::native::written(
            &self.ws,
            &input,
            wrote.as_deref(),
            (from, &cwd, now),
        );
    }
}
