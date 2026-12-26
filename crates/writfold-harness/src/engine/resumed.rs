//! What an agent is told of a resume (#849), after its conversation and
//! before what is new in its next request. A row of its own, so that what
//! was sent before is sent again byte for byte (#990).
use super::Agent;
use crate::event::Released;

/// The source of the row that says a session was resumed.
pub const RESUMED_SOURCE: &str = "harness";

const RESUMED: &str = "This is a resumed session. The work tree may have changed since the earlier tool results in this conversation: read a file again before you rely on what it said.";

/// Every agent there now is to be told.
pub(super) fn owed<'a>(agents: impl Iterator<Item = &'a mut Agent>) {
    for agent in agents {
        agent.resume_note = Some(true);
    }
}

/// Put the row into `released` when it is owed.
pub(super) fn say(state: &mut Agent, released: &mut Vec<Released>) {
    if state.resume_note != Some(true) {
        return;
    }
    state.resume_note = Some(false);
    let at = released
        .iter()
        .position(|row| matches!(row, Released::Prompt { .. }))
        .unwrap_or(released.len());
    released.insert(
        at,
        Released::Note {
            source: RESUMED_SOURCE.to_owned(),
            text: RESUMED.to_owned(),
        },
    );
}
