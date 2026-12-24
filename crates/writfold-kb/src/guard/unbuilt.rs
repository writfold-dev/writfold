//! A rule whose facts cannot be read because the KB has no index yet (or
//! one that has to be built again), or because another process is
//! building it (#1226). The guard's hooks build
//! no index, so in a new work tree every requirement is unknown, which
//! takes the rule's action. A rule that matches every shell call would
//! then refuse the command that builds the index too, and nothing an
//! agent can run would get it out. So one call is not judged then: the
//! shell command that is exactly [`BRIEF`].
//!
//! The exception is this narrow on purpose. The command is compared as
//! bytes, after spaces at both ends are taken off; the shell is not
//! parsed, so no prefix, argument, second command, second line or path to
//! the program passes. It holds only while the index is missing or being
//! built: a rule that read its facts decides this command as any other,
//! and so does one whose index is damaged or cannot be read.
use super::pre::Decided;
use super::require::{Context, Evaluated};
use crate::error::KbError;
use serde_json::{Map, Value};
use writfold_core::guard::Decision;

/// The one command, as it must be given.
pub const BRIEF: &str = "writfold kb brief";

/// Why the KB could not be read, when the reason is that it has no index
/// or that one is being built: what a refused call is told.
pub fn why(error: &KbError) -> Option<String> {
    let by_itself = format!("Run `{BRIEF}` by itself, then try again");
    match error {
        KbError::NoIndex { again: false } => Some(format!(
            "cannot read the KB: there is no index yet. {by_itself}"
        )),
        KbError::NoIndex { again: true } => Some(format!(
            "cannot read the KB: its index has to be built again. {by_itself}"
        )),
        KbError::Building { holder, .. } => Some(format!(
            "cannot read the KB: its index is being built by {holder}. {by_itself}"
        )),
        _ => None,
    }
}

/// Why the KB could not be read, for every other reason. A busy index is
/// said without the error's count of milliseconds: that is the wait of a
/// command, and a hook of the guard waits two seconds in all (#1270,
/// [`crate::index::wait::GUARD_WAIT`]).
pub fn unread(error: &KbError) -> String {
    match error {
        KbError::Busy(_) => "cannot read the KB (its index is busy: another process is writing \
                             it. Try again)"
            .into(),
        other => format!("cannot read the KB ({other})"),
    }
}

/// Whether the call is the shell command [`BRIEF`] and nothing else.
fn builds(input: &Map<String, Value>) -> bool {
    let command = input
        .get("tool_input")
        .and_then(|t| t.get("command"))
        .and_then(Value::as_str);
    super::event::is_shell(input) && command.is_some_and(|c| c.trim_matches(' ') == BRIEF)
}

/// The decision for a call no rule could read its facts for, when the
/// call is the one that builds the index: it passes, and stderr says why.
pub fn passed(input: &Map<String, Value>, evaluated: &[(Evaluated, Context)]) -> Option<Decided> {
    let unbuilt = !evaluated.is_empty() && evaluated.iter().all(|(_, context)| context.unbuilt);
    (unbuilt && builds(input)).then(|| Decided {
        decision: Decision::Pass,
        reasons: Vec::new(),
        stderr: format!(
            "writfold kb hook: the KB has no index yet, so no rule was asked about `{BRIEF}`, which builds it\n"
        ),
        rules: Vec::new(),
        members: Vec::new(),
        carried: 0,
    })
}
