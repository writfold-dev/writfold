//! Which of the four modes a session may be in, and who may change it
//! (#1296, `proofs/Calculus/Mode.lean`,
//! `docs/rfcs/2026-12-24-approval-modes.md`). What a mode asks is
//! `approval::standing`'s; these decide the mode. The host reads the flags,
//! the two files and the keys; nothing here is wired yet.
//!
//! Laws (each a theorem in `Calculus.Mode`, linked by `*_implements`):
//! - `ceiling_holds`: no start, resume, key or switch leaves a session looser
//!   than its ceiling.
//! - `project_mode_only_narrows`: a project's word can only lower the ceiling.
//! - `absent_at_most_auto`: with no operator the ceiling is auto at most.
//! - `switch_needs_operator`: only the operator's keys, command, flag or own
//!   file switch a mode; never the model, a tool, a child, a project's file
//!   or a message from another session.
//! - `open_needs_unlock`: a switch opens only where open was unlocked, or on
//!   the operator's yes in the box.
//! - `key_never_unlocks`, `cycle_needs_allowance`: a key reaches open only
//!   after the operator allowed it, in this session or in their own file.
//! - `resume_never_open`, `open_starts_by_flag`: neither a resume nor a
//!   file's start mode opens; only the flag does.
//! - `child_mode_at_most_parent`: a child is never looser than its session.
use super::approval::Mode;

/// How loose a mode is: a higher number asks less.
pub fn rank(mode: Mode) -> u8 {
    match mode {
        Mode::Confirm => 0,
        Mode::Auto => 1,
        Mode::Flow => 2,
        Mode::Open => 3,
    }
}

/// The one of two modes that asks more.
pub fn stricter(a: Mode, b: Mode) -> Mode {
    if rank(a) <= rank(b) { a } else { b }
}

/// Whether a mode is allowed under a ceiling.
pub fn within(mode: Mode, ceiling: Mode) -> bool {
    rank(mode) <= rank(ceiling)
}

/// The loosest mode a sitting may be in: the operator's own ceiling for the
/// folder, the project's, and auto when no person is at the terminal.
pub fn ceiling(folder: Option<Mode>, project: Option<Mode>, present: bool) -> Mode {
    let mut most = if present { Mode::Open } else { Mode::Auto };
    if let Some(mode) = folder {
        most = stricter(most, mode);
    }
    if let Some(mode) = project {
        most = stricter(most, mode);
    }
    most
}

/// Who asks for a mode.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Asker {
    /// The operator's Shift+Tab.
    Key,
    /// `/mode NAME` typed, or a row of the `/mode` screen chosen.
    Command,
    /// A flag of the command line.
    Flag,
    /// The operator's own harness file.
    OwnFile,
    Model,
    Tool,
    Child,
    /// A project's harness file.
    Project,
    /// A message from another session.
    Peer,
}

/// Whether the asker is the operator.
pub fn operator(asker: Asker) -> bool {
    matches!(
        asker,
        Asker::Key | Asker::Command | Asker::Flag | Asker::OwnFile
    )
}

/// The answer to the box that says what open means.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpenAnswer {
    /// Open now, and in Shift+Tab for the rest of this session.
    Session,
    /// Open now, and put it in Shift+Tab from now on.
    Keep,
    No,
}

/// Whether open is one of Shift+Tab's stops: the operator allowed it in this
/// session (`--open`, or a yes to the box), or their own file keeps it
/// there. A session's allowance ends with it: a resume asks again.
pub fn in_cycle(allowed: bool, kept: bool) -> bool {
    allowed || kept
}

/// Whether an answer writes `open_in_cycle` into the operator's own file.
pub fn keeps(answer: OpenAnswer) -> bool {
    matches!(answer, OpenAnswer::Keep)
}

/// Where Shift+Tab goes: confirm, auto, flow, open if it is in the cycle,
/// and round. A stop above the ceiling goes round to confirm.
pub fn next(current: Mode, open_in_cycle: bool, ceiling: Mode) -> Mode {
    let step = match current {
        Mode::Confirm => Mode::Auto,
        Mode::Auto => Mode::Flow,
        Mode::Flow => {
            if open_in_cycle {
                Mode::Open
            } else {
                Mode::Confirm
            }
        }
        Mode::Open => Mode::Confirm,
    };
    if within(step, ceiling) {
        step
    } else {
        Mode::Confirm
    }
}

/// What comes of asking for a mode.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Turned {
    /// The session is in this mode from the next call on.
    To(Mode),
    /// The box that says what open means is to be shown.
    Box,
    /// The operator said no.
    Declined,
    /// The folder or the project allows less.
    AboveCeiling,
    /// Only the operator switches.
    NotTheOperator,
}

/// A switch to `wanted`. `unlocked` says that open is in the cycle, and
/// `answer` is what the operator said in the box, if they did.
pub fn switch(
    wanted: Mode,
    asker: Asker,
    unlocked: bool,
    answer: Option<OpenAnswer>,
    ceiling: Mode,
) -> Turned {
    if !operator(asker) {
        return Turned::NotTheOperator;
    }
    if !within(wanted, ceiling) {
        return Turned::AboveCeiling;
    }
    match wanted {
        Mode::Open => {
            if unlocked {
                Turned::To(Mode::Open)
            } else {
                match answer {
                    None => Turned::Box,
                    Some(OpenAnswer::Session | OpenAnswer::Keep) => Turned::To(Mode::Open),
                    Some(OpenAnswer::No) => Turned::Declined,
                }
            }
        }
        Mode::Confirm | Mode::Auto | Mode::Flow => Turned::To(wanted),
    }
}

/// The mode a session starts in: the flag's, refused when it is above the
/// ceiling (`None`); else the operator's file's, under the ceiling. A file
/// never starts a session in open.
pub fn start(flag: Option<Mode>, file: Option<Mode>, ceiling: Mode) -> Option<Mode> {
    match flag {
        Some(asked) => {
            if within(asked, ceiling) {
                Some(asked)
            } else {
                None
            }
        }
        None => {
            let word = match file {
                None | Some(Mode::Open) => Mode::Auto,
                Some(Mode::Confirm) => Mode::Confirm,
                Some(Mode::Auto) => Mode::Auto,
                Some(Mode::Flow) => Mode::Flow,
            };
            Some(stricter(word, ceiling))
        }
    }
}

/// The mode a resumed session is in: the one it was in, under the ceiling,
/// and auto for one that was open. A flag is judged as at a start.
pub fn resume(was: Mode, flag: Option<Mode>, ceiling: Mode) -> Option<Mode> {
    match flag {
        Some(asked) => start(Some(asked), None, ceiling),
        None => {
            let word = match was {
                Mode::Open => Mode::Auto,
                Mode::Confirm => Mode::Confirm,
                Mode::Auto => Mode::Auto,
                Mode::Flow => Mode::Flow,
            };
            Some(stricter(word, ceiling))
        }
    }
}

/// The mode a child's calls are judged in: its session's. Its grants narrow
/// what it may do at all.
pub fn child_mode(session: Mode) -> Mode {
    session
}

#[cfg(test)]
mod tests;
