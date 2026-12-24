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
//! - `reach_within_approval`: every part of the reach that was admitted
//!   is held or approved for that rung, and only what the call asked for is
//!   admitted.
//! - `reach_cover_is_partial`: a session cover of the folders clears the
//!   folders rung only; `outside_never_covered`: no cover clears `outside`.
//! - `uncontained_needs_approval`: a command runs uncontained only when the
//!   call asked for `outside` and the call was approved.
//! - `contained_when_not_asked`: a call that did not ask for `outside` runs
//!   contained or not at all; missing containment never becomes an open
//!   run by itself.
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
//! - `agent_never_open`, `open_only_for_the_command_line`,
//!   `contained_needs_cover`, `network_needs_approval`: a gate's command
//!   started through the agent is contained, with the network only when
//!   declared and approved; the command line contains when it can.
//! - `work_clears_its_rung`, `child_work_narrows`, `work_reserved`: a work
//!   folder is the tree, so a write there needs write (#1292).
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

/// Why a command may not start.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Barred {
    ReadOnly,
    NoShell,
    Write,
    Network,
    /// A named folder beyond the work tree, which needs an approval.
    Folder,
    /// Leaving the sandbox, which needs an approval.
    Outside,
    Uncontained,
}

/// The kernel's answer for one command.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Admission {
    Run {
        write: bool,
        network: bool,
        /// Named folders beyond the work tree are bound.
        folders: bool,
        contained: bool,
    },
    Refused(Barred),
}

/// What the call asked for beyond a read-only run in the work tree: the
/// reach ladder (`write` and `network` as before, named `folders`, and
/// `outside`, which is everything).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Reach {
    pub write: bool,
    pub network: bool,
    pub folders: bool,
    pub outside: bool,
}

/// What the operator approved, rung by rung: an answer for one rung is not
/// an answer for another.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Approved {
    pub write: bool,
    pub network: bool,
    pub folders: bool,
    pub outside: bool,
}

/// Whether a command may start and how. `approved` says, for each rung,
/// whether the operator approved it for this call; a rung the agent neither
/// holds nor has approved refuses the call with that rung's own reason.
pub fn admit(
    worker: Worker,
    held: Grants,
    contained: Fact,
    asked: Reach,
    approved: Approved,
) -> Admission {
    if let Worker::ReadOnly = worker {
        return Admission::Refused(Barred::ReadOnly);
    }
    if !grants::allows(held, Effect::Shell) {
        return Admission::Refused(Barred::NoShell);
    }
    if asked.outside {
        return if approved.outside {
            Admission::Run {
                write: true,
                network: true,
                folders: asked.folders,
                contained: false,
            }
        } else {
            Admission::Refused(Barred::Outside)
        };
    }
    if asked.write && !approved.write && !grants::allows(held, Effect::Write) {
        return Admission::Refused(Barred::Write);
    }
    if asked.network && !approved.network && !grants::allows(held, Effect::Network) {
        return Admission::Refused(Barred::Network);
    }
    if asked.folders && !approved.folders {
        return Admission::Refused(Barred::Folder);
    }
    match contained {
        Fact::Met => Admission::Run {
            write: asked.write,
            network: asked.network,
            folders: asked.folders,
            contained: true,
        },
        Fact::Unmet | Fact::Unknown => Admission::Refused(Barred::Uncontained),
    }
}

/// What a call reaches once the session's work folders are read as the
/// tree (#1292). `covered`: every folder the call names is a work folder or
/// lies in one (`approval::covers_work`); `writes`: one of them is to be
/// written. A covered folder is no longer a folder beyond the tree, and a
/// write there is a write of the tree. Nothing else changes.
pub fn with_work(asked: Reach, covered: bool, writes: bool) -> Reach {
    if !covered {
        return asked;
    }
    Reach {
        write: asked.write || writes,
        network: asked.network,
        folders: false,
        outside: asked.outside,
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

/// Which door a gate's command is started from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Door {
    /// The harness's `kb` tool: an agent asked for it.
    Agent,
    /// `writfold kb gate run` as an operator (or another tool, such as
    /// Claude Code) types it.
    Cli,
}

/// Why a gate's command may not start through the agent's door.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Shut {
    /// The gate declares no `outputs`, so what it may write is not known.
    Undeclared,
    /// Containment is not available on this machine.
    Unavailable,
    /// The gate declares the network and the operator has not approved it.
    Network,
}

/// How a gate's command is started.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Plan {
    /// In the sandbox: the tree read-only, the gate's declared outputs
    /// writable, the network only when `network`.
    Contained {
        network: bool,
    },
    /// As before, uncontained, and the receipt records `contained = false`.
    Open,
    Refused(Shut),
}

/// How a gate's command starts (#456). `declared` says the definition
/// names its `outputs`; `network` says it declares the network; `approved`
/// says the operator approved that network for this call. The agent's door
/// never starts a command uncontained; the command-line door contains when
/// it can and otherwise runs the gate as it always did, said on the receipt.
pub fn gate_plan(
    door: Door,
    available: bool,
    declared: bool,
    network: bool,
    approved: bool,
) -> Plan {
    match door {
        Door::Agent => {
            if !declared {
                return Plan::Refused(Shut::Undeclared);
            }
            if !available {
                return Plan::Refused(Shut::Unavailable);
            }
            if network && !approved {
                return Plan::Refused(Shut::Network);
            }
            Plan::Contained { network }
        }
        Door::Cli => {
            if declared && available {
                Plan::Contained { network }
            } else {
                Plan::Open
            }
        }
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
