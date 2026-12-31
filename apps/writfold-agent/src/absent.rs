//! Who sat at a session (#1072): read from its journal, and whether a
//! sitting with no operator may go on with it. The kernels are Core's
//! `native::absent`, proved; reading the journal is here.
use crate::journal::Line;
use writfold_core::native::absent::{self, Asked, Found, Journaled, Sat, Start};
use writfold_harness::event::Event;

/// What a person is told on opening a session only programs had.
pub const MET: &str =
    "A program had this session. Now that you opened it, no program can go on with it.";

/// What the journal's lines say of who sat at its session.
pub fn sat(rows: &[Line]) -> Sat {
    let said = rows.iter().filter_map(|row| match row {
        Line::Applied(Event::Configure(setup)) if setup.no_operator => Some(Journaled::Program),
        Line::Applied(Event::Configure(_)) => Some(Journaled::Person),
        Line::Applied(_) => Some(Journaled::Other),
        Line::Released(_)
        | Line::Intent { .. }
        | Line::Report(_)
        | Line::Stood(_)
        | Line::Given(_)
        | Line::Reconciled { .. }
        | Line::Abandoned { .. }
        | Line::OutOfRequests(_)
        | Line::Goal(_)
        | Line::Cleared { .. }
        | Line::ChangeOpen(_)
        | Line::ChangeClosed { .. }
        | Line::Fate(_)
        | Line::Asked { .. }
        | Line::PictureSent(_)
        | Line::PictureSettled(_)
        | Line::PictureLeft(_)
        | Line::TextWithheld(_)
        | Line::ComposeLook(_)
        | Line::External(_)
        | Line::Unknown { .. } => None,
    });
    said.fold(Sat::Unsaid, absent::seat)
}

/// A sitting that does not start: one line, and exit 2.
#[derive(Debug)]
pub struct Refused(pub String);

impl std::fmt::Display for Refused {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

/// Whether a sitting with no operator may go on with session `id`, whose
/// journal holds `rows`.
pub fn goes_on(id: &str, rows: &[Line]) -> Result<(), Refused> {
    let asked = Asked {
        write: false,
        resume: true,
    };
    // Nesting, writing and the plan are not looked at yet (#1074).
    let found = Found {
        had_operator: absent::had_operator(sat(rows)),
        nested: false,
        others_open: false,
        plan: false,
        plan_allowed: false,
    };
    match absent::start(asked, found) {
        Start::Go => Ok(()),
        Start::Refuse(_) => Err(Refused(format!(
            "session {id} was opened at a terminal; a sitting with no operator continues only its own sessions; next: start a new one"
        ))),
    }
}
