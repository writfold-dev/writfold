//! How a command starts from its held effects (#1352): free when `Run` at
//! `Guarded` is held, else contained with only the accesses `held` names, or
//! refused when containment is unavailable or no run/gate is held.
use super::{Act, At, Bind, Effect};
use crate::guard::Fact;
use alloc::vec::Vec;

/// Why a command cannot start from its held effects.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NoStart {
    /// Neither a command run nor a gate run is held in the permit.
    NotHeld,
    /// Containment is not available and no free run is held.
    Uncontained,
}

/// How a command starts from its held effects.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Start {
    /// Outside the sandbox: only when `Run` at `Guarded` is held.
    Free,
    /// Inside the sandbox, with only the accesses `held` names.
    Contained {
        write: bool,
        network: bool,
        binds: Vec<Bind>,
    },
    /// Not started.
    Refused(NoStart),
}

/// Copy a slice of interned words into an owned vector.
fn copy_words(words: &[u64]) -> Vec<u64> {
    let mut out = Vec::new();
    let mut index = 0;
    while index < words.len() {
        out.push(words[index]);
        index += 1;
    }
    out
}

/// A folder beyond the work tree that `effect` holds for binding, if any.
/// Reserved places and the work tree itself are never bound as extra folders.
fn folder_bind(effect: &Effect) -> Option<Bind> {
    let beyond = matches!(effect.at, At::Beyond | At::Guarded);
    if !beyond {
        return None;
    }
    match effect.act {
        Act::Read => Some(Bind {
            path: copy_words(&effect.name),
            write: false,
        }),
        Act::Write => Some(Bind {
            path: copy_words(&effect.name),
            write: true,
        }),
        Act::Run
        | Act::Reach
        | Act::Fetch
        | Act::Send
        | Act::Commit
        | Act::Push
        | Act::Publish
        | Act::Deliver
        | Act::Report
        | Act::Kb
        | Act::Gate
        | Act::Plan
        | Act::Skill
        | Act::Spawn
        | Act::Mail
        | Act::Ask => None,
    }
}

/// How a command starts from the effects its permit holds (#1352):
/// free when `Run` at `Guarded` is held; else contained when `contained` is
/// `Fact::Met`, with the tree writable when `Write` at `Tree` is held, the
/// network when `Reach` is held, and each held beyond-tree folder bound for
/// its use; refused when neither `Run` nor `Gate` is held, or when
/// containment is not available and no free run is held.
pub fn binds(held: &[Effect], contained: Fact) -> Start {
    let mut can_run = false;
    let mut free = false;
    let mut write = false;
    let mut network = false;
    let mut folders = Vec::new();
    let mut index = 0;
    while index < held.len() {
        let effect = &held[index];
        match effect.act {
            Act::Run => {
                can_run = true;
                if matches!(effect.at, At::Guarded) {
                    free = true;
                }
            }
            Act::Gate => can_run = true,
            Act::Write => {
                if matches!(effect.at, At::Tree) {
                    write = true;
                }
            }
            Act::Reach => network = true,
            Act::Read
            | Act::Fetch
            | Act::Send
            | Act::Commit
            | Act::Push
            | Act::Publish
            | Act::Deliver
            | Act::Report
            | Act::Kb
            | Act::Plan
            | Act::Skill
            | Act::Spawn
            | Act::Mail
            | Act::Ask => {}
        }
        if let Some(folder) = folder_bind(effect) {
            folders.push(folder);
        }
        index += 1;
    }
    if free {
        return Start::Free;
    }
    if !can_run {
        return Start::Refused(NoStart::NotHeld);
    }
    match contained {
        Fact::Met => Start::Contained {
            write,
            network,
            binds: folders,
        },
        Fact::Unmet | Fact::Unknown => Start::Refused(NoStart::Uncontained),
    }
}
