//! Which instruction files a session loads (#846,
//! `proofs/Calculus/Instructions.lean`). The host finds the candidates and
//! lists them nearest the working directory first; this answers, for each,
//! whether it is loaded or why it is not. A file is loaded whole or left
//! out: there is no answer for a part of one. Finding the files, reading
//! them, their owner and mode, and the text the model is given are the
//! host's (tested, not proved).
//!
//! Laws (each a theorem in `Calculus.Instructions`, linked by
//! `instructions_plan_spec`):
//! - `agents_before_claude`: `CLAUDE.md` is loaded only where the same
//!   directory has no `AGENTS.md`.
//! - `whole_or_skipped`: every candidate gets exactly one answer.
//! - `loaded_is_fit`: a loaded file is text and within the file bound.
//! - `bound_held`: the sizes loaded sum to at most the room.
//! - `nearest_first`: a file is left out for room only when the files
//!   nearer the working directory took it.
//! - `outside_is_operators`: a file above the work tree is loaded only
//!   when it is the operator's own and nobody else can write it.
//! - `inside_the_tree`: a project file is loaded only when it resolves
//!   inside the work tree.
//! - `loaded_once`: two names of one file load it once.
use alloc::vec::Vec;

/// The two names read, in the order they are preferred.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Name {
    Agents,
    Claude,
}

/// Where a candidate stands.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Place {
    /// At the top of the work tree or below it.
    Project,
    /// In a folder above the work tree.
    Above,
    /// In the operator's configuration folder.
    Config,
}

/// One candidate, as the host found it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Candidate {
    /// The directory it stands in, interned.
    pub dir: usize,
    pub name: Name,
    pub place: Place,
    /// The file the name resolves to, interned.
    pub file: usize,
    /// The resolved file is inside the work tree.
    pub inside: bool,
    /// Its folder is the home folder or under it.
    pub home: bool,
    /// The operator owns it and nobody else can write it.
    pub own: bool,
    /// It was read whole and is UTF-8.
    pub text: bool,
    pub size: usize,
}

/// What becomes of a candidate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verdict {
    /// Given to the model, whole.
    Load,
    /// Another name of a file already loaded.
    Same,
    /// `AGENTS.md` stands in the same directory.
    Beside,
    /// Outside the work tree and not the operator's alone.
    Foreign,
    /// A project file that resolves outside the work tree.
    Outside,
    /// Not UTF-8, or it could not be read.
    Unreadable,
    /// Larger than one file may be.
    Large,
    /// The files nearer the working directory left no room for it.
    Full,
}

fn is_agents(name: Name) -> bool {
    match name {
        Name::Agents => true,
        Name::Claude => false,
    }
}

/// Whether `dir` has an `AGENTS.md` among the candidates.
fn has_agents(all: &[Candidate], dir: usize) -> bool {
    let mut i = 0;
    while i < all.len() {
        if all[i].dir == dir && is_agents(all[i].name) {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether `file` is among those loaded.
fn has(took: &[usize], file: usize) -> bool {
    let mut i = 0;
    while i < took.len() {
        if took[i] == file {
            return true;
        }
        i += 1;
    }
    false
}

/// What the file's place answers, before its bytes are considered.
fn placed(c: &Candidate) -> Verdict {
    match c.place {
        Place::Project => {
            if c.inside {
                Verdict::Load
            } else {
                Verdict::Outside
            }
        }
        Place::Above => {
            if c.home && c.own {
                Verdict::Load
            } else {
                Verdict::Foreign
            }
        }
        Place::Config => {
            if c.own {
                Verdict::Load
            } else {
                Verdict::Foreign
            }
        }
    }
}

/// What its bytes answer, once its place allows it.
fn fits(c: &Candidate, most: usize, left: usize) -> Verdict {
    if !c.text {
        Verdict::Unreadable
    } else if c.size > most {
        Verdict::Large
    } else if c.size > left {
        Verdict::Full
    } else {
        Verdict::Load
    }
}

/// The answer for one candidate, given what nearer ones took and the room
/// they left.
fn judge(all: &[Candidate], took: &[usize], c: &Candidate, most: usize, left: usize) -> Verdict {
    if has(took, c.file) {
        return Verdict::Same;
    }
    if !is_agents(c.name) && has_agents(all, c.dir) {
        return Verdict::Beside;
    }
    let verdict = placed(c);
    if let Verdict::Load = verdict {
        fits(c, most, left)
    } else {
        verdict
    }
}

/// One answer per candidate, in the order given (nearest first): `most` is
/// the bound on one file and `room` the bound on all of them.
pub fn plan(all: &[Candidate], most: usize, room: usize) -> Vec<Verdict> {
    let mut said = Vec::new();
    let mut took = Vec::new();
    let mut left = room;
    let mut i = 0;
    while i < all.len() {
        let verdict = judge(all, &took, &all[i], most, left);
        if let Verdict::Load = verdict {
            took.push(all[i].file);
            left -= all[i].size;
        }
        said.push(verdict);
        i += 1;
    }
    said
}

#[cfg(test)]
mod tests;
