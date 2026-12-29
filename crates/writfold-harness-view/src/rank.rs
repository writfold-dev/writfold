//! The one matcher and the one order of the lists under the prompt (#1044,
//! #1669), and the letters they mark. Classes, in this order: the letters
//! are the name, which is the last of a path; it begins with them; it holds
//! them as one run; the path does; the name holds them in order; the path
//! does.
//! Inside a class the shorter stands first, then the source's own order;
//! with no letters its own order is all.
use std::ops::RangeInclusive;

/// The most rows kept for one word; the count row says when there are more.
const KEPT: usize = 200;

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

/// Whether two letters are the same, whatever the case.
fn same(one: char, other: char) -> bool {
    one.eq_ignore_ascii_case(&other)
        || !(one.is_ascii() && other.is_ascii()) && one.to_lowercase().eq(other.to_lowercase())
}

/// Where `wanted` stands in `text` as one run: its first byte and the byte
/// after it. ASCII letters are looked for byte by byte, which is what keeps
/// a large tree quick.
fn run(text: &str, wanted: &str) -> Option<(usize, usize)> {
    if wanted.is_ascii() {
        let wanted = wanted.as_bytes();
        let Some(first) = wanted.first() else {
            return Some((0, 0));
        };
        let text = text.as_bytes();
        return (text.iter().enumerate())
            .filter(|(_, byte)| byte.eq_ignore_ascii_case(first))
            .find(|&(at, _)| {
                (text.get(at..at.saturating_add(wanted.len())))
                    .is_some_and(|held| held.eq_ignore_ascii_case(wanted))
            })
            .map(|(at, _)| (at, at.saturating_add(wanted.len())));
    }
    text.char_indices().find_map(|(at, _)| {
        let rest = text.get(at..)?;
        let mut held = rest.char_indices();
        let mut end = at;
        for letter in wanted.chars() {
            let (from, c) = held.next().filter(|(_, c)| same(*c, letter))?;
            end = at.saturating_add(from).saturating_add(c.len_utf8());
        }
        Some((at, end))
    })
}

/// Whether `text` holds the letters of `wanted` in order, telling each
/// place to `at`. They are looked for from the end, so that they gather at
/// the file's name.
fn ordered(text: &str, wanted: &str, mut at: impl FnMut(usize, usize)) -> bool {
    if wanted.is_ascii() {
        let mut held = text.bytes().enumerate().rev();
        return wanted.bytes().rev().all(|letter| {
            let found = held.find(|(_, byte)| byte.eq_ignore_ascii_case(&letter));
            if let Some((from, _)) = found {
                at(from, from.saturating_add(1));
            }
            found.is_some()
        });
    }
    let mut held = text.char_indices().rev();
    wanted.chars().rev().all(|letter| {
        let found = held.find(|(_, c)| same(*c, letter));
        if let Some((from, c)) = found {
            at(from, from.saturating_add(c.len_utf8()));
        }
        found.is_some()
    })
}

/// Where the last name begins; a folder's path ends with `/`, which is
/// part of its name.
fn name_at(path: &str) -> usize {
    let name = path.strip_suffix('/').unwrap_or(path);
    name.rfind('/').map_or(0, |slash| slash.saturating_add(1))
}

/// How `letters` match `path`, whatever the case; `None` when they do not.
pub fn class(path: &str, letters: &str) -> Option<Class> {
    let nothing = |_, _| {};
    // Every class holds the letters in order: most files stop here.
    if !ordered(path, letters, nothing) {
        return None;
    }
    let name = path.get(name_at(path)..).unwrap_or(path);
    let begins = run(name, letters).filter(|(from, _)| *from == 0);
    Some(if begins == Some((0, name.len())) {
        Class::Exact
    } else if begins.is_some() {
        Class::Prefix
    } else {
        within(path, name, letters)
    })
}

/// The class of a match by where it stands alone: `name` is the path's
/// last.
fn within(path: &str, name: &str, letters: &str) -> Class {
    if run(name, letters).is_some() {
        Class::NameRun
    } else if run(path, letters).is_some_and(|(from, _)| from == 0) {
        Class::PathPrefix
    } else if run(path, letters).is_some() {
        Class::PathRun
    } else if ordered(name, letters, |_, _| {}) {
        Class::NameOrder
    } else {
        Class::PathOrder
    }
}

/// The bytes of `path` that matched `letters`, in order, as ranges.
pub fn marks(path: &str, letters: &str) -> Vec<(usize, usize)> {
    if letters.is_empty() || class(path, letters).is_none() {
        return Vec::new();
    }
    let name = path.get(name_at(path)..).unwrap_or(path);
    let class = within(path, name, letters);
    let from = match class {
        Class::Exact | Class::Prefix | Class::NameRun | Class::NameOrder => name_at(path),
        Class::PathPrefix | Class::PathRun | Class::PathOrder => 0,
    };
    let text = path.get(from..).unwrap_or_default();
    let shifted = |(a, b): (usize, usize)| (a.saturating_add(from), b.saturating_add(from));
    match class {
        Class::Exact | Class::Prefix | Class::NameRun | Class::PathPrefix | Class::PathRun => {
            run(text, letters).map(shifted).into_iter().collect()
        }
        Class::NameOrder | Class::PathOrder => {
            let mut found: Vec<(usize, usize)> = Vec::new();
            ordered(text, letters, |a, b| {
                let (a, b) = shifted((a, b));
                match found.last_mut() {
                    Some(last) if last.0 == b => last.0 = a,
                    _ => found.push((a, b)),
                }
            });
            found.reverse();
            found
        }
    }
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
    let mut found: Vec<((Class, usize, O), T)> = items
        .filter_map(|(hay, order, item)| {
            let class = class(hay, letters)?.max(best);
            let length = if letters.is_empty() { 0 } else { hay.len() };
            (class <= worst).then_some(((class, length, order), item))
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
/// (#1685). Each item gives one or more fields to match against; its class is
/// the best (lowest) class across its fields. With no letters, every item
/// stands strictly in its source's own order (`order`).
pub fn rank_fields<'a, O: Copy + Ord, T, F>(
    items: impl Iterator<Item = (F, O, T)>,
    letters: &str,
    source: Source,
) -> (Vec<T>, usize)
where
    F: AsRef<[&'a str]>,
{
    let (best_floor, worst) = source.classes().into_inner();
    let shorter = source.shorter_first() && !letters.is_empty();
    let mut found: Vec<((Class, usize, O), T)> = items
        .filter_map(|(fields, order, item)| {
            let fields = fields.as_ref();
            if letters.is_empty() {
                return Some(((Class::Exact, 0, order), item));
            }
            let (matched_class, matched_len) = fields
                .iter()
                .filter_map(|hay| {
                    let c = class(hay, letters)?.max(best_floor);
                    (c <= worst).then_some((c, hay.len()))
                })
                .min()?;
            let length = if shorter { matched_len } else { 0 };
            Some(((matched_class, length, order), item))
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

#[cfg(test)]
mod tests;
