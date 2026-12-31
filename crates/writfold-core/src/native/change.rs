//! Multi-file change admission, crash recovery report, and command-observed
//! view renewal (#1736, #1740, `proofs/Calculus/Change.lean`).
//!
//! Laws (each a theorem in `Calculus.Change`, linked by `*_implements`):
//! - `whole_needs_whole_view`: `write` over an existing file or `delete`
//!   admits only with a current view of the whole file.
//! - `observed_renews_named`, `observed_never_whole`,
//!   `observed_never_witnesses`: a digest observed after a command renews
//!   the view for a named splice, never grants a whole view, and never
//!   witnesses a `saw:` requirement.
//! - `renew_never_mends_lost`, `renew_never_mends_stale`: a command never
//!   mends a lost or stale view.
//! - `move_two_cells`, `move_keeps_bytes`: a move names two cells (target
//!   written first, source removed second), refuses moving onto the same
//!   cell, and keeps bytes at source or target in every prefix.
//! - `unknown_never_admits`: a cell whose standing could not be taken is
//!   refused, whatever is wanted.
//! - `stands_writes_nothing`, `stands_names_what_holds`: recovery from an
//!   open journal line yields no write and names exactly what holds the new
//!   value.

/// What an agent holds of one file (#1584, #1736, #1740).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Held {
    /// The harness has told this agent nothing about the file.
    None,
    /// The harness is not sure what the agent holds (resume, rewind,
    /// unreadable record, or file moved while digesting).
    Lost,
    /// A view at write generation `g` that does not cover the whole file
    /// (a partial read, or a digest observed after a command).
    Named(u64),
    /// A view of the whole file at write generation `g` (whole read or own
    /// write).
    Whole(u64),
}

/// What a command's observed write gives: a named view at the file's new
/// write generation, never a whole view.
pub fn observed(generation: u64) -> Held {
    Held::Named(generation)
}

/// Whether a held view admits a named splice (`before`/`after`) at the
/// file's present write generation.
pub fn admits_named(held: Held, generation: u64) -> bool {
    match held {
        Held::None => true,
        Held::Lost => false,
        Held::Named(g) | Held::Whole(g) => g == generation,
    }
}

/// Whether a held view admits a whole-file `write` over an existing file
/// or a `delete` at the file's present write generation.
pub fn admits_whole(held: Held, generation: u64) -> bool {
    match held {
        Held::Whole(g) => g == generation,
        Held::None | Held::Lost | Held::Named(_) => false,
    }
}

/// Renew an agent's view of a file that its own command changed: only when
/// the agent had no view or held a view that was current when the command
/// began (`g == file_generation && matched_before`). A lost view stays lost
/// and a stale view stays stale. The renewed view is `observed(new_generation)`
/// (named only, never whole).
pub fn renew_observed(
    held: Held,
    file_generation: u64,
    matched_before: bool,
    new_generation: u64,
) -> Held {
    match held {
        Held::None => observed(new_generation),
        Held::Lost => Held::Lost,
        Held::Named(g) | Held::Whole(g) => {
            if g == file_generation && matched_before {
                observed(new_generation)
            } else {
                held
            }
        }
    }
}

/// Whether an observed change from a command witnesses a `saw:`
/// requirement: never (`observed_never_witnesses`).
pub fn observed_saw(_held: Held, _recorded: bool, _whole: bool) -> bool {
    false
}

/// What the store's reader found for one cell at decision time.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Standing {
    /// Nothing exists at the cell.
    Absent,
    /// The file exists, its digest was taken, and (if the agent held a
    /// digest) it matches the file's present bytes.
    Stands { held: Held, generation: u64 },
    /// The file exists, and its present bytes differ from the agent's held
    /// digest (another writer changed it).
    Moved,
    /// The cell's standing could not be taken (unreadable, missing digest,
    /// or IO error).
    Unknown,
}

/// What preimage one write in a change requires.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Want {
    /// `create` or a `move` target: the cell must be absent.
    Absent,
    /// `write` (`allow_absent = true`) or `delete` (`allow_absent = false`):
    /// requires a current whole view when the cell exists.
    Whole { allow_absent: bool },
    /// `before`/`after` splice: requires a named-admitting view on an
    /// existing file.
    Named,
    /// `move` source: file must exist, its digest taken at decision time,
    /// and any held view of it must be current.
    Found,
}

/// One cell write in a change, identified by a canonical cell number `cell`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Entry {
    pub cell: u64,
    pub want: Want,
    pub standing: Standing,
}

/// The two cell writes a `move` expands into, in execution order: target
/// first (must be absent), source second (must stand at its found digest).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MoveCells {
    pub first: Entry,
    pub second: Entry,
}

/// Expand a `move` into its two cells: target first, source second.
pub fn move_cells(src: u64, dst: u64, src_standing: Standing, dst_standing: Standing) -> MoveCells {
    MoveCells {
        first: Entry {
            cell: dst,
            want: Want::Absent,
            standing: dst_standing,
        },
        second: Entry {
            cell: src,
            want: Want::Found,
            standing: src_standing,
        },
    }
}

/// Why a change was refused before any write.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// No entries in the change.
    Empty,
    /// A cell is named twice in one change.
    Duplicate,
    /// A cell's standing could not be taken.
    Unknown,
    /// A cell wanted absent already exists.
    Exists,
    /// A cell wanted present is absent.
    Missing,
    /// The agent's view of the cell is lost.
    Lost,
    /// The file changed since the agent's view.
    Stale,
    /// A whole-file write or delete lacks a current whole-file view.
    NotWhole,
}

/// The admission verdict for a change.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Admitted {
    Yes,
    Refused { at: usize, why: Refusal },
}

/// Check one entry's standing against its preimage requirement.
pub fn check_one(want: Want, standing: Standing) -> Option<Refusal> {
    match (standing, want) {
        (Standing::Unknown, _) => Some(Refusal::Unknown),
        (Standing::Absent, Want::Absent | Want::Whole { allow_absent: true }) => None,
        (
            Standing::Absent,
            Want::Whole {
                allow_absent: false,
            }
            | Want::Named
            | Want::Found,
        ) => Some(Refusal::Missing),
        (Standing::Moved, Want::Absent) | (Standing::Stands { .. }, Want::Absent) => {
            Some(Refusal::Exists)
        }
        (Standing::Moved, Want::Whole { .. } | Want::Named | Want::Found) => Some(Refusal::Stale),
        (
            Standing::Stands {
                held: Held::Lost, ..
            },
            Want::Whole { .. } | Want::Named | Want::Found,
        ) => Some(Refusal::Lost),
        (Standing::Stands { held, generation }, Want::Whole { .. }) => {
            if admits_whole(held, generation) {
                None
            } else if matches!(held, Held::Whole(_)) {
                Some(Refusal::Stale)
            } else {
                Some(Refusal::NotWhole)
            }
        }
        (Standing::Stands { held, generation }, Want::Named | Want::Found) => {
            if admits_named(held, generation) {
                None
            } else {
                Some(Refusal::Stale)
            }
        }
    }
}

/// Whether `cell` already appeared among `entries[0..before]`.
pub fn seen_before(entries: &[Entry], before: usize, cell: u64) -> bool {
    let mut j = 0;
    while j < before && j < entries.len() {
        if entries[j].cell == cell {
            return true;
        }
        j += 1;
    }
    false
}

/// Admit a whole change before any write: non-empty, no duplicate cell,
/// and every entry's standing satisfies its want. Names the first failing
/// entry on refusal.
pub fn admit(entries: &[Entry]) -> Admitted {
    if entries.is_empty() {
        return Admitted::Refused {
            at: 0,
            why: Refusal::Empty,
        };
    }
    let mut i = 0;
    while i < entries.len() {
        if seen_before(entries, i, entries[i].cell) {
            return Admitted::Refused {
                at: i,
                why: Refusal::Duplicate,
            };
        }
        if let Some(why) = check_one(entries[i].want, entries[i].standing) {
            return Admitted::Refused { at: i, why };
        }
        i += 1;
    }
    Admitted::Yes
}

/// What a startup recovery look found at one cell of an open change.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Found {
    /// Holds the new value (digest matches `after`, or ref tip/ancestor).
    New,
    /// Holds the old value (digest matches `before`).
    Old,
    /// Holds neither (another writer moved it, or unreadable).
    Other,
}

/// What stands after a stop: a report only, yielding no write.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stands {
    All,
    Some { hold: usize },
    None,
}

/// Classify what stands for an open change from what each cell holds.
/// Yields no write (`stands_writes_nothing`, `stands_names_what_holds`).
pub fn stands(found: &[Found]) -> Stands {
    let mut hold = 0;
    let mut i = 0;
    while i < found.len() {
        match found[i] {
            Found::New => hold += 1,
            Found::Old | Found::Other => {}
        }
        i += 1;
    }
    if hold == 0 {
        Stands::None
    } else if hold == found.len() {
        Stands::All
    } else {
        Stands::Some { hold }
    }
}

pub mod cell;
pub use cell::{
    CellAdmit, CellOutcome, CellRefusal, CellStanding, CellWant, Rule, admit_cell, stands_after,
};

#[cfg(test)]
mod tests;
