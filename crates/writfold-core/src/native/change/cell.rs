//! Unified single-cell change admission and post-stop standing report across
//! files, refs, and records (#1737, `docs/rfcs/2026-12-26-one-change-three-stores.md`,
//! `proofs/Calculus/Change.lean`).
//!
//! Laws (proved in `Calculus.Change`, linked in `Writfold.Core.Conform.Change`):
//! - `admit_cell_requires_scope`: no cell outside the held scope is admitted.
//! - `admit_cell_unknown_refused`: a cell whose standing is unknown is refused,
//!   whatever is wanted.
//! - `admit_cell_digest_exact`: a digest-pinned cell admits only when its
//!   present digest equals the expected digest and its view admits named edits.
//! - `admit_cell_whole_needs_whole`: a whole-view requirement over an existing
//!   cell admits only with a current whole view.
//! - `stands_after_writes_nothing`, `stands_after_exact`: post-stop standing
//!   yields no write and counts exactly the readable cells holding the new
//!   value or having it as an ancestor.
use super::{Held, Stands, admits_named, admits_whole};

/// The closed list of rewrite rules a cell change may carry (#1737).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rule {
    /// Put new bytes or a new ref/record value.
    Put,
    /// Apply a named splice to the standing bytes.
    Splice,
    /// Remove the cell.
    Delete,
    /// Move bytes from a source cell to an absent target cell.
    Move,
    /// Append a line or allocate the next ordinal under the store's lock.
    Append,
}

/// What preimage one unified cell write requires (#1737).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CellWant {
    /// Cell must be absent (create, move target, new branch/worktree).
    Absent,
    /// Cell must satisfy a held view (`whole = true` for whole-file write/delete).
    View { whole: bool },
    /// Named bytes splice over an existing cell.
    Bytes,
    /// Exact digest / ref tip / base pinned at decision time.
    Digest(u64),
}

/// What the store's reader found for one cell at decision time (#1737).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CellStanding {
    /// Nothing exists at the cell.
    Absent,
    /// The cell exists with `digest`, held view `held`, and store generation `generation`.
    Stands {
        digest: u64,
        held: Held,
        generation: u64,
    },
    /// The cell exists and differs from the agent's held digest.
    Moved,
    /// The cell's standing could not be taken.
    Unknown,
}

/// Why one cell write was refused before any write (#1737).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CellRefusal {
    /// The cell is not inside the agent's held scope.
    OutOfScope,
    /// The cell's standing could not be taken.
    Unknown,
    /// A cell wanted absent already exists.
    Exists,
    /// A cell wanted present is absent (or rule requires an existing cell).
    Missing,
    /// The agent's view of the cell is lost.
    Lost,
    /// The cell changed since the agent's view or does not match the pinned digest.
    Stale,
    /// A whole-file requirement lacks a current whole-file view.
    NotWhole,
}

/// Admission verdict for one unified cell write (#1737).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CellAdmit {
    Admit,
    Refused(CellRefusal),
}

/// Admission check when the cell is absent.
fn admit_absent(want: CellWant, rule: Rule) -> CellAdmit {
    match want {
        CellWant::Absent => match rule {
            Rule::Put | Rule::Move | Rule::Append => CellAdmit::Admit,
            Rule::Delete | Rule::Splice => CellAdmit::Refused(CellRefusal::Missing),
        },
        CellWant::View { whole: true } => match rule {
            Rule::Put => CellAdmit::Admit,
            Rule::Splice | Rule::Delete | Rule::Move | Rule::Append => {
                CellAdmit::Refused(CellRefusal::Missing)
            }
        },
        CellWant::View { whole: false } | CellWant::Bytes | CellWant::Digest(_) => {
            CellAdmit::Refused(CellRefusal::Missing)
        }
    }
}

/// Admission check for a whole-file view requirement over a standing cell.
fn admit_stands_whole(held: Held, generation: u64) -> CellAdmit {
    if admits_whole(held, generation) {
        CellAdmit::Admit
    } else {
        match held {
            Held::Lost => CellAdmit::Refused(CellRefusal::Lost),
            Held::Whole(_) => CellAdmit::Refused(CellRefusal::Stale),
            Held::None | Held::Named(_) => CellAdmit::Refused(CellRefusal::NotWhole),
        }
    }
}

/// Admission check for a named/bytes requirement over a standing cell.
fn admit_stands_named(held: Held, generation: u64) -> CellAdmit {
    if admits_named(held, generation) {
        CellAdmit::Admit
    } else {
        match held {
            Held::Lost => CellAdmit::Refused(CellRefusal::Lost),
            Held::None | Held::Named(_) | Held::Whole(_) => CellAdmit::Refused(CellRefusal::Stale),
        }
    }
}

/// Admission check when the cell exists and stands at `digest`.
fn admit_stands(want: CellWant, digest: u64, held: Held, generation: u64) -> CellAdmit {
    match want {
        CellWant::Absent => CellAdmit::Refused(CellRefusal::Exists),
        CellWant::View { whole: true } => admit_stands_whole(held, generation),
        CellWant::View { whole: false } | CellWant::Bytes => admit_stands_named(held, generation),
        CellWant::Digest(expected) => match held {
            Held::Lost => CellAdmit::Refused(CellRefusal::Lost),
            Held::None | Held::Named(_) | Held::Whole(_) => {
                if digest == expected && admits_named(held, generation) {
                    CellAdmit::Admit
                } else {
                    CellAdmit::Refused(CellRefusal::Stale)
                }
            }
        },
    }
}

/// Decide whether one cell write across files, refs, or records is admitted
/// before any write occurs (#1737).
pub fn admit_cell(in_scope: bool, want: CellWant, rule: Rule, standing: CellStanding) -> CellAdmit {
    match standing {
        CellStanding::Unknown => CellAdmit::Refused(CellRefusal::Unknown),
        CellStanding::Absent => {
            if in_scope {
                admit_absent(want, rule)
            } else {
                CellAdmit::Refused(CellRefusal::OutOfScope)
            }
        }
        CellStanding::Moved => {
            if !in_scope {
                CellAdmit::Refused(CellRefusal::OutOfScope)
            } else if matches!(want, CellWant::Absent) {
                CellAdmit::Refused(CellRefusal::Exists)
            } else {
                CellAdmit::Refused(CellRefusal::Stale)
            }
        }
        CellStanding::Stands {
            digest,
            held,
            generation,
        } => {
            if in_scope {
                admit_stands(want, digest, held, generation)
            } else {
                CellAdmit::Refused(CellRefusal::OutOfScope)
            }
        }
    }
}

/// What startup recovery observed at one cell of an open change across files,
/// refs, or records (#1737).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CellOutcome {
    /// Expected post-change digest or planned commit identity.
    pub expected: u64,
    /// Present digest or tip observed on disk / in Git.
    pub actual: u64,
    /// For refs: whether the planned commit is an ancestor of the present tip.
    pub is_ancestor: bool,
    /// Whether the cell was readable when recovery looked.
    pub readable: bool,
}

/// Classify what stands after a stop from each cell's observed outcome.
/// Yields a report only and performs no write (#1737).
pub fn stands_after(cells: &[CellOutcome]) -> Stands {
    let mut hold = 0;
    let mut i = 0;
    while i < cells.len() {
        let cell = cells[i];
        if cell.readable && (cell.actual == cell.expected || cell.is_ancestor) {
            hold += 1;
        }
        i += 1;
    }
    if hold == 0 {
        Stands::None
    } else if hold == cells.len() {
        Stands::All
    } else {
        Stands::Some { hold }
    }
}
