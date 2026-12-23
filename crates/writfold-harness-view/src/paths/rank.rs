//! The order of the file list and the letters it marks (#1044). Four
//! classes, in this order: the file's name holds the letters as one run;
//! the path does; the name holds them in order; the path does. Inside a
//! class the shorter path stands first, then path order.

/// The most rows kept for one word; the count row says when there are more.
const KEPT: usize = 200;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Class {
    NameRun,
    PathRun,
    NameOrder,
    PathOrder,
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

fn class(path: &str, letters: &str) -> Option<Class> {
    let nothing = |_, _| {};
    // Every class holds the letters in order: most files stop here.
    if !ordered(path, letters, nothing) {
        return None;
    }
    let name = path.get(name_at(path)..).unwrap_or(path);
    Some(if run(name, letters).is_some() {
        Class::NameRun
    } else if run(path, letters).is_some() {
        Class::PathRun
    } else if ordered(name, letters, nothing) {
        Class::NameOrder
    } else {
        Class::PathOrder
    })
}

/// The bytes of `path` that matched `letters`, in order, as ranges.
pub(super) fn marks(path: &str, letters: &str) -> Vec<(usize, usize)> {
    let Some(class) = class(path, letters).filter(|_| !letters.is_empty()) else {
        return Vec::new();
    };
    let from = match class {
        Class::NameRun | Class::NameOrder => name_at(path),
        Class::PathRun | Class::PathOrder => 0,
    };
    let text = path.get(from..).unwrap_or_default();
    let shifted = |(a, b): (usize, usize)| (a.saturating_add(from), b.saturating_add(from));
    match class {
        Class::NameRun | Class::PathRun => run(text, letters).map(shifted).into_iter().collect(),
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

/// The best rows for `letters`, in order, and how many files match in all.
pub fn matching<'a>(
    files: impl Iterator<Item = &'a String>,
    letters: &str,
) -> (Vec<String>, usize) {
    let mut found: Vec<(Class, usize, &String)> = files
        .filter_map(|path| Some((class(path, letters)?, path.len(), path)))
        .collect();
    let all = found.len();
    if all > KEPT {
        found.select_nth_unstable(KEPT);
        found.truncate(KEPT);
    }
    found.sort_unstable();
    let rows = found.into_iter().map(|(_, _, path)| path.clone());
    (rows.collect(), all)
}

#[cfg(test)]
mod tests;
