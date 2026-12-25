//! The `deliver` site's checks (#475): once the guard rules pass a delivery
//! call, its candidate (the call's subject) is checked over its exact
//! bytes by the evaluation `writfold kb deliver check` runs
//! ([`writfold_kb::deliver::site::check`]); the call passes only when the
//! candidate is ready. A candidate that is not ready is refused with the
//! verb's own report: each failure with its rule, its line and its fix.
use super::CorePolicy;
use crate::site_event;
use writfold_core::guard::{Decision, Fact, combine};
use writfold_core::native::policy::judge;
use writfold_core::site::Posture;
use writfold_harness::{
    id::{AgentId, CallId},
    site::Verdict,
    tool::{Call, Kind},
};
use writfold_kb::guard::site as guard_site;

/// The most of the report the refusal shows, in characters.
const SHOWN: usize = 4_000;

impl CorePolicy {
    pub(super) fn delivery_checked(&mut self, call: &Call) -> Verdict {
        let id = call.subject.trim();
        let checked = writfold_kb::deliver::site::check(
            &self.ws.root,
            &self.cwd,
            &self.session,
            (id, None),
            Some(self.now()),
        );
        match checked {
            Ok(done) if done.ready => Verdict::pass(),
            Ok(done) => {
                let report: String = done.text.trim_end().chars().take(SHOWN).collect();
                Verdict::deny(
                    &format!("delivery candidate {id} is not ready:\n{report}"),
                    &format!("repair the candidate, then writfold kb deliver check {id}"),
                )
            }
            Err(why) => Verdict::deny(
                &format!(
                    "delivery candidate {id} could not be checked: {why}; an undecided site never passes"
                ),
                "writfold kb deliver status",
            ),
        }
    }

    /// The `publish` site (#469): the call's candidate is first checked as
    /// at the `deliver` site, then the delivery guard is asked over the
    /// candidate's own bytes and the named route, as the host will send
    /// them. A publish that would not pass is refused here with what it
    /// owes; one the host cannot judge is never passed.
    pub(super) fn publish_checked(&mut self, call: &Call) -> Verdict {
        let checked = self.delivery_checked(call);
        if checked.decision != Decision::Pass {
            return checked;
        }
        let planned = writfold_kb::deliver::host::plan(
            &self.ws.root,
            &self.cwd,
            &self.session,
            (call.subject.trim(), call.args.trim()),
            (None, self.now()),
        );
        match planned {
            Ok(_) => Verdict::pass(),
            Err(why) => Verdict::deny(
                &format!("publish refused: {why}"),
                "writfold kb deliver status",
            ),
        }
    }

    /// The send of a report draft (#890), judged at the site a publish is,
    /// so that a guard rule on `publish` can refuse it: the call the host
    /// journals, or why it may not go.
    pub(crate) fn report_send(&mut self, id: &str) -> Result<Call, String> {
        let call = Call {
            net: true,
            shows: Vec::new(),
            commit: None,
            id: CallId(u64::MAX),
            agent: AgentId::MAIN,
            tool: "publish".into(),
            kind: Kind::Publish,
            subject: format!("report {id}"),
            args: String::new(),
        };
        self.pinned().map_err(|verdict| verdict.reason)?;
        let event = site_event::of(self, 0, &call, None);
        let places = (self.cwd.as_path(), self.home.as_deref());
        let sited = guard_site::decide(
            &self.ws,
            &event.canonical(),
            places,
            self.now(),
            Posture::Deny,
        );
        let decided = combine(sited.decision, judge(Fact::Met, sited.posture, sited.basis));
        match decided {
            Decision::Pass => Ok(call),
            Decision::Deny | Decision::Ask => Err(format!(
                "a guard rule does not allow it: {}",
                sited.reasons.join("; ")
            )),
        }
    }
}
