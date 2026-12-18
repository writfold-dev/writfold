//! One supervised command (#456, `proofs/Calculus/Run.lean`): whether it
//! may start, under what containment, and how what it changed on disk is
//! attributed to it. Containment itself (Landlock, seccomp), observing the
//! file system before and after, and supervising the process are the
//! host's: containment, not proof.
//!
//! Laws (each a theorem in `Calculus.Run`, linked by `admit_implements`
//! and `attribute_implements`):
//! - `readonly_never_runs`: a read-only worker never runs a command.
//! - `run_within_grants`: a command runs only with `shell` granted, and
//!   with write or network access exactly when it asked for it and holds it.
//! - `contained_unless_granted`: a command runs uncontained only when the
//!   containment fact is not met and the policy is an explicit grant that
//!   was given; under the default policy it never runs uncontained.
//! - `violation_survives_gap`: a change to a reserved place, outside the
//!   granted tree, or by a command without write access, is a violation
//!   even if the inventory is incomplete.
//! - `clean_needs_complete`: a command is reported as having changed
//!   nothing only from a complete inventory.
//! - `run_never_credits`: a command's outcome is never gate credit; only
//!   Core's own gate path records a receipt.
use super::grants::{self, Effect, Grants};
use crate::guard::Fact;

/// Whether the worker may change anything at all.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Worker {
    ReadOnly,
    Writer,
}

/// What the project's policy says when containment is unavailable. The
/// default refuses; an explicit grant is a separate, recorded answer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Uncontained {
    Refuse,
    Grant(bool),
}

/// Why a command may not start.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Barred {
    ReadOnly,
    NoShell,
    Write,
    Network,
    Uncontained,
}

/// The kernel's answer for one command.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Admission {
    Run {
        write: bool,
        network: bool,
        contained: bool,
    },
    Refused(Barred),
}

/// Whether a command may start and how.
pub fn admit(
    worker: Worker,
    held: Grants,
    contained: Fact,
    policy: Uncontained,
    write: bool,
    network: bool,
) -> Admission {
    if let Worker::ReadOnly = worker {
        return Admission::Refused(Barred::ReadOnly);
    }
    if !grants::allows(held, Effect::Shell) {
        return Admission::Refused(Barred::NoShell);
    }
    if write && !grants::allows(held, Effect::Write) {
        return Admission::Refused(Barred::Write);
    }
    if network && !grants::allows(held, Effect::Network) {
        return Admission::Refused(Barred::Network);
    }
    match contained {
        Fact::Met => Admission::Run {
            write,
            network,
            contained: true,
        },
        Fact::Unmet | Fact::Unknown => match policy {
            Uncontained::Grant(true) => Admission::Run {
                write,
                network,
                contained: false,
            },
            Uncontained::Grant(false) | Uncontained::Refuse => {
                Admission::Refused(Barred::Uncontained)
            }
        },
    }
}

/// Where one observed change landed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Landed {
    /// Inside the tree the call was granted.
    Granted,
    /// Elsewhere in the work tree.
    Outside,
    /// `.git`, the KB or `.writfold/`.
    Reserved,
}

/// What a command's changes say.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Attribution {
    Clean,
    Changed(usize),
    Violation,
    Unknown,
}

/// Attribute the changes observed around one command. `complete` says
/// the before and after inventories were both whole.
pub fn attribute(changes: &[Landed], complete: bool, write: bool) -> Attribution {
    let mut i = 0;
    while i < changes.len() {
        match changes[i] {
            Landed::Granted => {
                if !write {
                    return Attribution::Violation;
                }
            }
            Landed::Outside | Landed::Reserved => return Attribution::Violation,
        }
        i += 1;
    }
    if !complete {
        return Attribution::Unknown;
    }
    if changes.is_empty() {
        Attribution::Clean
    } else {
        Attribution::Changed(changes.len())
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
