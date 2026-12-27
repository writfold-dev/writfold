//! The marks the harness's sites leave for `sites.whole` (#767, RFC
//! 2026-12-19-sites-whole): the same lines under the same names the hook
//! host's shared site code writes (`guard::seen`), so the census reads a
//! native session as it reads a hosted one. A call's `pre` mark carries the
//! decision and the call's id; its `post` mark names the `pre` it answers.
use super::{CorePolicy, event_input};
use serde_json::{Map, Value};
use writfold_core::guard::Decision;
use writfold_harness::{
    port::Asked,
    site::{Site, Verdict},
    tool::Call,
};
use writfold_kb::guard::seen;

impl CorePolicy {
    /// Leave the mark of the site just judged, best effort: a lost mark only
    /// shows as a hole, it never decides a call.
    pub(super) fn leave_mark(&self, asked: &Asked<'_>, verdict: &Verdict) {
        match (asked.site, asked.call) {
            (Site::PostTool | Site::SubagentReturn, Some(call)) => {
                seen::mark(&self.ws, &self.call_input(call), &self.cwd, ("post", ""));
            }
            (Site::Stop, _) => {
                let event = if asked.agent.0 == 0 {
                    "stop"
                } else {
                    "subagent-stop"
                };
                self.leave_site(event);
            }
            (Site::PreCompact, _) => self.leave_site("pre-compact"),
            (Site::PostCompact, _) => self.leave_site("post-compact"),
            (Site::SessionStart | Site::SessionEnd, _) => {}
            (_, Some(call)) => {
                let decided = match verdict.decision.word() {
                    Decision::Pass => "pass",
                    Decision::Deny => "deny",
                    Decision::Ask => "ask",
                };
                let input = self.call_input(call);
                seen::mark(&self.ws, &input, &self.cwd, ("pre", decided));
            }
            _ => {}
        }
    }

    /// A child started: `site subagent-start`, which its stop implies.
    pub(super) fn leave_site(&self, event: &str) {
        let input = event_input("", &self.session, &self.cwd, &[]);
        seen::site(&self.ws, &input, &self.cwd, event);
    }

    /// The fields a call's mark reads: the session, the tool and the call.
    fn call_input(&self, call: &Call) -> Map<String, Value> {
        let call_id = call.id.0.to_string();
        event_input(
            "",
            &self.session,
            &self.cwd,
            &[("tool_name", &call.tool), ("tool_use_id", &call_id)],
        )
    }
}
