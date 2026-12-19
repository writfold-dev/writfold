//! One writer to a tree, and adopting what a child wrote (#526,
//! `proofs/Calculus/Fleet.lean`). Writing is a grant that only one live
//! agent holds on a work tree: the parent, waiting in its spawn call,
//! lends its own to a child that asks for it; a second child asking for the
//! shared tree is refused; a child that should write meanwhile gets a tree
//! of its own. What a child wrote there comes back as a commit the parent
//! adopts through a judged call, once, and only onto a base that has not
//! moved under the paths it touched.
//!
//! Laws (each a theorem in `Calculus.Fleet`, linked by `*_implements`):
//! - `one_writer`: `admit` gives the shared tree's write to a child only
//!   when no other live agent holds it.
//! - `own_tree_is_fresh`: a tree number issued is above every one issued.
//! - `adopt_needs_base`: `adopt` applies only when the base is an ancestor
//!   of the parent's tree now and no path touched changed since.
//! - `adopt_once`: a child's result is applied at most once.
//! - `taking_needs_all`: a result is applied only by the child's parent,
//!   from a tree of its own, once the child ended (and `adopt`'s laws).
//! - `write_needs_tree`: an agent writes in a shared tree only while it
//!   holds that tree's write.

/// Who holds write on the shared tree now.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Holder {
    /// The agent that is spawning (it waits in its spawn call).
    Parent,
    /// Nobody.
    Free,
    /// Another live agent.
    Other,
}

/// What a spawn's write ask comes to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Admit {
    /// The child did not ask to write.
    NoWrite,
    /// The child writes in a tree of its own.
    Own,
    /// The child writes in the shared tree, which the parent lends.
    Lend,
    /// Not granted: the shared tree has a writer, or the parent may not
    /// write.
    Refuse,
}

/// Whether a child may write. `ask`: its spawn asked for write; `may`: its
/// parent may write at all; `own_tree`: it asked for a tree of its own.
pub fn admit(ask: bool, may: bool, own_tree: bool, holder: Holder) -> Admit {
    if !ask {
        Admit::NoWrite
    } else if !may {
        Admit::Refuse
    } else if own_tree {
        Admit::Own
    } else {
        match holder {
            Holder::Other => Admit::Refuse,
            Holder::Parent | Holder::Free => Admit::Lend,
        }
    }
}

/// The next tree number after the last one issued; none when they ran out.
pub fn fresh(last: u64) -> Option<u64> {
    if last == u64::MAX {
        None
    } else {
        Some(last + 1)
    }
}

/// What adopting a child's commit comes to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Adopt {
    Apply,
    /// Its result was adopted already.
    Again,
    /// Its base is not an ancestor of the parent's tree now.
    BaseMoved,
    /// A path it touched changed in the parent's tree since its base.
    Conflict,
}

/// Whether to apply a child's commit. `done`: it was applied before;
/// `base_ancestor`: its base is an ancestor of the parent's tree now;
/// `clean`: no path it touched changed since that base. Nothing is
/// resolved automatically.
pub fn adopt(done: bool, base_ancestor: bool, clean: bool) -> Adopt {
    if done {
        Adopt::Again
    } else if !base_ancestor {
        Adopt::BaseMoved
    } else if !clean {
        Adopt::Conflict
    } else {
        Adopt::Apply
    }
}

/// What `adopt AGENT` comes to, before and after the Git facts are known.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Taking {
    /// The child's result is the caller's to take: what the base and the
    /// paths allow.
    Take(Adopt),
    /// The child is not the caller's: only a parent takes its child's work.
    NotTheirs,
    /// The child worked in the shared tree: it has no commit to take.
    NoTree,
    /// The child is still running: its tree is not its result yet.
    Running,
}

/// Whether the caller may take a child's result. `theirs`: the caller is
/// the child's parent; `own_tree`: the child had a tree of its own;
/// `ended`: its turn ended and its tree was sealed as a commit; the rest are
/// [`adopt`]'s.
pub fn taking(
    (theirs, own_tree, ended): (bool, bool, bool),
    (done, base_ancestor, clean): (bool, bool, bool),
) -> Taking {
    if !theirs {
        Taking::NotTheirs
    } else if !own_tree {
        Taking::NoTree
    } else if !ended {
        Taking::Running
    } else {
        Taking::Take(adopt(done, base_ancestor, clean))
    }
}

/// Whether an agent may write now: it was granted write, and in the
/// shared tree it holds that tree's write (a lender does not while its
/// child does).
pub fn writes(granted: bool, own_tree: bool, holds_shared: bool) -> bool {
    granted && (own_tree || holds_shared)
}

#[cfg(test)]
mod tests;
