//! What the host itself does for a sitting before its model speaks, and how
//! a program's sitting is narrowed (#1074).
use crate::{absent::Sitting, core_policy::CorePolicy, tools};
use writfold_harness::{event::View, id::AgentId};

/// Attach the session to `run` (`writfold kb resume RUN --here`).
pub(crate) fn attach(kb: &tools::Kb, run: &str) -> Result<(), String> {
    let line = format!("resume {run} --here");
    let call = writfold_harness::tool::Call {
        net: false,
        shows: Vec::new(),
        id: writfold_harness::id::CallId(0),
        agent: AgentId::MAIN,
        tool: "kb".into(),
        kind: writfold_harness::tool::Kind::Kb,
        subject: line,
        args: String::new(),
    };
    let done = writfold_harness::tool::Tool::run(kb, &call, &mut |_| {});
    // Core answers an unknown or closed run as a read with an exit trailer
    // (`# exit=2`), which is not an attachment: the session must not go on
    // against whatever run happens to be current.
    let refused = (done.text.lines())
        .filter_map(|line| line.strip_prefix("# exit="))
        .any(|rest| !rest.starts_with('0'));
    match done.status {
        writfold_harness::tool::Status::Ok if !refused => Ok(()),
        _ => Err(format!(
            "the session cannot start: run {run} cannot be resumed: {}; next: writfold kb runs",
            done.text.trim_end()
        )),
    }
}

/// Whether a call was refused because the sitting was started read-only.
pub(super) fn wants_write(view: &View) -> bool {
    matches!(view, View::Refused { reason, .. } if reason == writfold_harness::engine::READ_ONLY)
}

/// A program's sitting writes nothing in the KB. The engine refuses such a
/// call first; this holds where a call's words hid what it asked, and for a
/// skill's plan splice. What a command may write is the grants the engine
/// gives it (#1202).
pub(super) fn narrow(set: &mut tools::CoreTools, policy: &mut CorePolicy, sitting: Sitting) {
    let reads_only = sitting.program_write().is_some();
    set.kb.reads_only = reads_only;
    set.skill.kb.reads_only = reads_only;
    policy.skill.kb.reads_only = reads_only;
}
