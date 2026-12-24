//! Running a call as the driver does, with the rights it gives.
use super::*;

/// What a session's main agent holds in these tests; the network is not
/// among it, so a test asks for it with the operator's yes.
const SESSION_GRANTS: Grants = Grants {
    read: true,
    write: true,
    shell: true,
    network: false,
    kb: true,
    gate: true,
    plan: true,
    skill: true,
    spawn: true,
    mail: true,
    deliver: true,
    publish: true,
    commit: false,
    ask: true,
};

/// Run a call as the driver does: its rights first. A call the test
/// approved is one the operator said yes to.
pub(super) trait Given {
    fn run_given(&self, call: &Call, progress: &mut dyn FnMut(&str)) -> Outcome;
}

impl Given for Run {
    fn run_given(&self, call: &Call, progress: &mut dyn FnMut(&str)) -> Outcome {
        let answered = (self.approvals.lock()).is_ok_and(|yes| yes.contains(&call.id.0));
        let rights = Rights {
            open: false,
            held: SESSION_GRANTS,
            answered,
        };
        self.rights(call, rights);
        self.run(call, progress)
    }
}
