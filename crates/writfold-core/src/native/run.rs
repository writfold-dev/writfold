//! One supervised command (#456, `proofs/Calculus/Run.lean`): how what a
//! command changed on disk is attributed to it, and that a command's exit
//! is never gate credit. How a command starts from its held effects is
//! [`super::authority::binds`] (#1352). Containment itself (Landlock,
//! seccomp), observing the file system before and after, and supervising
//! the process are the host's: containment, not proof.
//!
//! Laws (each a theorem in `Calculus.Run`, linked by `*_implements`):
//! - `violation_survives_gap`: a change a contained command could have made
//!   to a reserved place, outside the granted tree, or without write access,
//!   is a violation even if the inventory is incomplete.
//! - `uncontained_never_violates`, `uncontained_never_owns`,
//!   `uncontained_sets_nothing_aside`: beside a command that was not
//!   contained nothing tells its writes from another program's, so every
//!   change is reported and none is blamed on it or counted as its own;
//!   `contained_is_judged`: a contained command is judged as before;
//!   `barred_for_every_writer`: what no writer may write does not depend on
//!   how a command ran.
//! - `contained_readonly_never_violates`, `contained_reserved_set_aside`,
//!   `elsewhere_never_counted`: what containment rules out is counted apart,
//!   never as the command's; `unguarded_never_set_aside`: and nothing else
//!   is.
//! - `clean_needs_complete`: a command is reported as having changed
//!   nothing only from a complete inventory.
//! - `run_never_credits`: a command's outcome is never gate credit; only
//!   Core's own gate path records a receipt.

/// Where one observed change landed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Landed {
    /// Inside the tree the call was granted.
    Granted,
    /// Elsewhere in the work tree.
    Outside,
    /// `.git`, the KB or `.writfold/`.
    Reserved,
    /// A place the call may not change that its sandbox left writable all
    /// the same, such as a nested repository's `.git`.
    Unguarded,
}

/// What a command's changes say.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Attribution {
    Clean,
    Changed(usize),
    Violation,
    Unknown,
    /// Changed while a command that was not contained ran: by it or by
    /// another program.
    Beside(usize),
}

/// How a command ran. A type of its own, so that no caller says "not
/// contained" by passing a `false` it did not think about.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Ran {
    Contained,
    Open,
}

/// What a command is told of the changes observed around it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Attributed {
    /// Its own changes, judged.
    pub own: Attribution,
    /// How many changes it could not have made.
    pub elsewhere: usize,
}

/// Whether the command could have made a change there. Containment binds
/// read-only what a call may not change, `Unguarded` apart.
pub fn could(contained: bool, write: bool, landed: Landed) -> bool {
    if !contained {
        return true;
    }
    match landed {
        Landed::Unguarded => true,
        Landed::Reserved => false,
        Landed::Granted | Landed::Outside => write,
    }
}

/// Whether a command was entitled to a change there. With `write`, what no
/// writer may write, however anything ran: the file tools refuse by it.
pub fn violates(write: bool, landed: Landed) -> bool {
    match landed {
        Landed::Granted => !write,
        Landed::Outside | Landed::Reserved | Landed::Unguarded => true,
    }
}

/// Attribute the changes observed around one command. `complete` says
/// the before and after inventories were both whole. Only a contained
/// command is judged: the others' changes may be anybody's.
pub fn attribute(changes: &[Landed], complete: bool, write: bool, ran: Ran) -> Attributed {
    let contained = match ran {
        Ran::Contained => true,
        Ran::Open => false,
    };
    let mut i = 0;
    let mut mine = 0;
    let mut bad = false;
    while i < changes.len() {
        let landed = changes[i];
        if could(contained, write, landed) {
            mine += 1;
            if violates(write, landed) {
                bad = true;
            }
        }
        i += 1;
    }
    let own = if contained && bad {
        Attribution::Violation
    } else if !complete {
        Attribution::Unknown
    } else if mine == 0 {
        Attribution::Clean
    } else if contained {
        Attribution::Changed(mine)
    } else {
        Attribution::Beside(mine)
    };
    Attributed {
        own,
        elsewhere: changes.len() - mine,
    }
}

/// Who produced an outcome.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Producer {
    /// Core's own `kb gate run`, which records its receipt.
    Gate,
    /// A supervised command, whatever its exit status or output.
    Command,
    /// Any other tool.
    Tool,
}

/// Whether an outcome can be gate credit.
pub fn credits(origin: Producer) -> bool {
    match origin {
        Producer::Gate => true,
        Producer::Command | Producer::Tool => false,
    }
}

#[cfg(test)]
mod tests;
