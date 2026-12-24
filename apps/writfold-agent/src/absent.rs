//! Who sat at a session (#1072): read from its journal, and whether a
//! sitting with no operator may go on with it. The kernels are Core's
//! `native::absent`, proved; reading the journal is here.
use crate::journal::Line;
use std::io::{self, Write};
use writfold_core::native::absent::{self, Asked, Found, Journaled, Sat, Start, Why};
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
        | Line::Reconciled { .. } => None,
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

/// Set on the commands this harness runs, beside `WRITFOLD_SESSION`. Claude
/// Code's plugin exports that one too, and a program there may start a
/// sitting; a command of a sitting here may not.
pub const IN_COMMAND: &str = "WRITFOLD_AGENT_COMMAND";

/// Who sits.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sitting {
    Person,
    /// `--script`: the operator's own recorded model, with nobody watching.
    Script,
    /// A program's `--prompt`, and whether it asked to write (#1074).
    Program {
        write: bool,
    },
}

impl Sitting {
    pub fn operator(self) -> bool {
        self == Sitting::Person
    }

    /// Whether it asked to write, when a program started it.
    pub fn program_write(self) -> Option<bool> {
        match self {
            Sitting::Program { write } => Some(write),
            Sitting::Person | Sitting::Script => None,
        }
    }
}

/// Whether a sitting with no operator starts on session `id`. `rows` is the
/// journal it goes on with, none for a new session. `others_open` is asked
/// only of a sitting that would write.
pub fn starts(
    id: &str,
    rows: Option<&[Line]>,
    sitting: Sitting,
    others_open: impl FnOnce() -> bool,
) -> Result<(), Refused> {
    let write = sitting.program_write() == Some(true);
    let inside = (sitting.program_write()).and_then(|_| std::env::var(IN_COMMAND).ok());
    let asked = Asked {
        write,
        resume: rows.is_some(),
    };
    // The plan is not looked at yet (#1074).
    let found = Found {
        had_operator: rows.is_some_and(|rows| absent::had_operator(sat(rows))),
        nested: inside.is_some(),
        others_open: write && others_open(),
        plan: false,
        plan_allowed: false,
    };
    let why = match absent::start(asked, found) {
        Start::Go => return Ok(()),
        Start::Refuse(why) => why,
    };
    Err(Refused(match why {
        Why::HadOperator => format!(
            "session {id} was opened at a terminal; a sitting with no operator continues only its own sessions; next: start a new one"
        ),
        Why::Nested => format!(
            "not started from inside session {}'s command; next: run it from your own shell",
            inside.unwrap_or_default()
        ),
        Why::NotAlone => {
            "another session is open in this work tree; next: run it in a worktree of its own"
                .to_owned()
        }
        Why::PlanNotAllowed => {
            "a sitting with no operator may not use this plan sign-in; next: set OPENAI_API_KEY"
                .to_owned()
        }
    }))
}

/// What is said, and the exit code, after a turn in which `refused` calls
/// were refused for want of `--write`: a settled turn is then code 8.
pub fn wanted_write(out: &mut impl Write, refused: usize, code: u8) -> io::Result<u8> {
    if refused == 0 {
        return Ok(code);
    }
    let calls = if refused == 1 {
        "call was"
    } else {
        "calls were"
    };
    writeln!(
        out,
        "read-only: {refused} {calls} refused for want of --write; next: if the change is wanted, ask again with --write"
    )?;
    Ok(if code == 0 { WANTED_WRITE } else { code })
}

/// The exit code of a settled turn that wanted to write and was not let.
pub const WANTED_WRITE: u8 = 8;
