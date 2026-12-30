//! The one matcher and the one order of the lists under the prompt (#1044,
//! #1669, #1688), and the letters they mark. Classes, in this order: the
//! letters are the name, which is the last of a path; it begins with them; it
//! holds them as one run; the path begins with them; the path holds them as
//! one run; the name holds them in order; the path does.
//! Inside a class the shorter stands first, then the source's own order;
//! with no letters its own order is all.
use std::ops::RangeInclusive;

pub mod bytes;
mod store;

pub use bytes::{
    MAX_PASSES_PER_CANDIDATE, class_bytes, class_passes, fold_into, marks_bytes, set_of,
};
pub use store::{INPUT_MATCH_CAP, Matcher, SLICE_SIZE, Stats, Store};

/// The most rows kept for one word; the count row says when there are more.
pub const KEPT: usize = 200;

/// How letters match; the better stands first.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Class {
    Exact,
    Prefix,
    NameRun,
    PathPrefix,
    PathRun,
    NameOrder,
    PathOrder,
}

/// What a list matches and how it breaks ties inside a class (#1685).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Source {
    Commands,
    Skills,
    Files,
    Models,
    Sessions,
    Reports,
    Agents,
}

impl Source {
    /// The classes this source accepts.
    pub fn classes(self) -> RangeInclusive<Class> {
        match self {
            Source::Files => Class::Exact..=Class::PathOrder,
            Source::Commands
            | Source::Skills
            | Source::Models
            | Source::Sessions
            | Source::Reports
            | Source::Agents => Class::Exact..=Class::PathRun,
        }
    }

    /// Whether a shorter candidate stands first inside a class when letters
    /// are typed.
    pub fn shorter_first(self) -> bool {
        match self {
            Source::Commands | Source::Sessions | Source::Reports => false,
            Source::Skills | Source::Files | Source::Models | Source::Agents => true,
        }
    }
}

/// Fold `needle` into lowercase bytes, using a stack buffer for short ASCII.
fn fold_query(letters: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(letters.len());
    fold_into(letters, &mut out);
    out
}

/// Class of `path` for already-folded `needle`.
fn class_folded(path: &str, needle: &[u8], runs: bool) -> Option<Class> {
    let name = bytes::name_at(path.as_bytes());
    if path.is_ascii() {
        return class_bytes(path.as_bytes(), name, needle, runs);
    }
    let mut folded = Vec::with_capacity(path.len());
    fold_into(path, &mut folded);
    class_bytes(&folded, name, needle, runs)
}

/// How `letters` match `path`, whatever the case; `None` when they do not.
pub fn class(path: &str, letters: &str) -> Option<Class> {
    let needle = fold_query(letters);
    class_folded(path, &needle, false)
}

/// The bytes of `path` that matched `letters`, in order, as ranges.
pub fn marks(path: &str, letters: &str) -> Vec<(usize, usize)> {
    if letters.is_empty() {
        return Vec::new();
    }
    let needle = fold_query(letters);
    let name = bytes::name_at(path.as_bytes());
    let mut out = Vec::new();
    if path.is_ascii() {
        let Some(found) = class_bytes(path.as_bytes(), name, &needle, false) else {
            return out;
        };
        marks_bytes(path.as_bytes(), name, &needle, found, &mut out);
        return out;
    }
    let mut folded = Vec::with_capacity(path.len());
    fold_into(path, &mut folded);
    let Some(found) = class_bytes(&folded, name, &needle, false) else {
        return out;
    };
    marks_bytes(&folded, name, &needle, found, &mut out);
    out
}

/// The bytes of `path` that matched `letters`, shifted by `offset` bytes
/// (e.g. for a leading `/` in a label).
pub fn shifted_marks(path: &str, letters: &str, offset: usize) -> Vec<(usize, usize)> {
    marks(path, letters)
        .into_iter()
        .map(|(a, b)| (a.saturating_add(offset), b.saturating_add(offset)))
        .collect()
}

/// The best of `items` for `letters`, in order, and how many match in all.
/// Each is its words, its place in the source's own order and what stands
/// for it; the order they come in changes nothing. `classes` are those the
/// source takes: a better match counts as the best of them, and a worse one
/// is none.
pub fn rank<'a, O: Copy + Ord, T>(
    items: impl Iterator<Item = (&'a str, O, T)>,
    letters: &str,
    classes: RangeInclusive<Class>,
) -> (Vec<T>, usize) {
    let (best, worst) = classes.into_inner();
    let needle = fold_query(letters);
    let runs = worst <= Class::PathRun;
    let mut found: Vec<((Class, usize, O), T)> = items
        .filter_map(|(hay, order, item)| {
            if letters.is_empty() {
                return Some(((best, 0, order), item));
            }
            let class = class_folded(hay, &needle, runs)?.max(best);
            (class <= worst).then_some(((class, hay.len(), order), item))
        })
        .collect();
    let all = found.len();
    if all > KEPT {
        found.select_nth_unstable_by_key(KEPT, |(key, _)| *key);
        found.truncate(KEPT);
    }
    found.sort_unstable_by_key(|(key, _)| *key);
    (found.into_iter().map(|(_, item)| item).collect(), all)
}

/// The best of `items` for `letters` under `source`'s class and tie rules
/// (#1685, #1688). Each item gives one or more fields to match against; its
/// class is the best (lowest) class across its fields. With no letters, every
/// item stands strictly in its source's own order (`order`).
///
/// For input-thread sources (every [`Source`] other than [`Source::Files`]),
/// at most [`INPUT_MATCH_CAP`] (1,024) candidates are examined per key (K6).
pub fn rank_fields<'a, O: Copy + Ord, T, F>(
    items: impl Iterator<Item = (F, O, T)>,
    letters: &str,
    source: Source,
) -> (Vec<T>, usize)
where
    F: AsRef<[&'a str]>,
{
    let (rows, all, _) = rank_fields_counted(items, letters, source);
    (rows, all)
}

/// Same as [`rank_fields`], also returning how many candidates were examined
/// so K6 can be asserted directly.
pub fn rank_fields_counted<'a, O: Copy + Ord, T, F>(
    items: impl Iterator<Item = (F, O, T)>,
    letters: &str,
    source: Source,
) -> (Vec<T>, usize, usize)
where
    F: AsRef<[&'a str]>,
{
    let (best_floor, worst) = source.classes().into_inner();
    let shorter = source.shorter_first() && !letters.is_empty();
    let runs = worst <= Class::PathRun;
    let needle = fold_query(letters);
    let wanted = set_of(&needle);
    let cap = if source == Source::Files {
        usize::MAX
    } else {
        INPUT_MATCH_CAP
    };
    let mut examined = 0_usize;
    let mut found: Vec<((Class, usize, O), T)> = Vec::new();
    for (fields, order, item) in items.take(cap) {
        examined = examined.saturating_add(1);
        if letters.is_empty() {
            found.push(((Class::Exact, 0, order), item));
            continue;
        }
        let matched = fields
            .as_ref()
            .iter()
            .filter_map(|hay| {
                if hay.is_ascii() && wanted & !set_of(hay.as_bytes()) != 0 {
                    return None;
                }
                let c = class_folded(hay, &needle, runs)?.max(best_floor);
                (c <= worst).then_some((c, hay.len()))
            })
            .min();
        if let Some((matched_class, matched_len)) = matched {
            let length = if shorter { matched_len } else { 0 };
            found.push(((matched_class, length, order), item));
        }
    }
    let all = found.len();
    if all > KEPT {
        found.select_nth_unstable_by_key(KEPT, |(key, _)| *key);
        found.truncate(KEPT);
    }
    found.sort_unstable_by_key(|(key, _)| *key);
    (
        found.into_iter().map(|(_, item)| item).collect(),
        all,
        examined,
    )
}

#[cfg(test)]
mod small_tests;
#[cfg(test)]
mod tests;
