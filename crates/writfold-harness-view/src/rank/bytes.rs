//! Byte-level matcher primitives in the kernel subset (#1688): plain loops
//! over `&[u8]` and whole numbers, with zero panics and zero allocations per
//! candidate. Moves into `crates/writfold-words` unchanged in step W6.
use super::Class;

/// K4 budget: a candidate's bytes are scanned at most five times per key.
pub const MAX_PASSES_PER_CANDIDATE: usize = 5;

/// An ASCII letter in lower case; every other byte as it is.
#[inline]
pub fn low(byte: u8) -> u8 {
    if byte.is_ascii_uppercase() {
        byte | 0x20
    } else {
        byte
    }
}

/// Append `text` lowercased byte-for-byte into `out`: ASCII uppercase folds
/// in place, and a non-ASCII character folds when its Unicode lowercase has
/// the exact same UTF-8 byte length (RFC decision 2). `out` always grows by
/// exactly `text.len()` bytes so every character boundary matches `text`.
pub fn fold_into(text: &str, out: &mut Vec<u8>) {
    if text.is_ascii() {
        for &byte in text.as_bytes() {
            out.push(low(byte));
        }
        return;
    }
    let mut enc = [0_u8; 4];
    for c in text.chars() {
        if c.is_ascii() {
            out.push(low(c as u8));
            continue;
        }
        let orig_len = c.len_utf8();
        let mut folded = [0_u8; 4];
        let mut folded_len = 0_usize;
        let mut same_len = true;
        for lower in c.to_lowercase() {
            let bytes = lower.encode_utf8(&mut enc).as_bytes();
            let next = folded_len.saturating_add(bytes.len());
            if next > orig_len {
                same_len = false;
                break;
            }
            if let Some(dst) = folded.get_mut(folded_len..next) {
                dst.copy_from_slice(bytes);
            }
            folded_len = next;
        }
        if same_len && folded_len == orig_len {
            if let Some(slice) = folded.get(..folded_len) {
                out.extend_from_slice(slice);
            }
        } else {
            out.extend_from_slice(c.encode_utf8(&mut enc).as_bytes());
        }
    }
}

/// The bytes `text` holds, as a 64-bit set: one bit for each folded byte's
/// low six bits. A text that holds a needle holds each of its bytes, so a
/// needle with a bit the text lacks cannot match (law `quick_no_is_no`, K3).
#[inline]
pub fn set_of(text: &[u8]) -> u64 {
    let mut set = 0_u64;
    let mut i = 0_usize;
    while let Some(&byte) = text.get(i) {
        set |= 1_u64 << (low(byte) & 63);
        i = i.saturating_add(1);
    }
    set
}

/// Whether a UTF-8 byte is the first byte of a character.
#[inline]
pub fn first(byte: u8) -> bool {
    byte & 0xC0 != 0x80
}

/// The byte after the UTF-8 character that begins at `at`.
#[inline]
pub fn unit_end(text: &[u8], at: usize) -> usize {
    let mut end = at.saturating_add(1);
    while let Some(&byte) = text.get(end) {
        if first(byte) {
            break;
        }
        end = end.saturating_add(1);
    }
    end.min(text.len())
}

/// Whether `hay` holds the bytes `unit` at `at`, whatever the case of its
/// ASCII letters. `unit` is already in lower case.
#[inline]
pub fn here(hay: &[u8], at: usize, unit: &[u8]) -> bool {
    let Some(end) = at.checked_add(unit.len()) else {
        return false;
    };
    let Some(slice) = hay.get(at..end) else {
        return false;
    };
    let mut k = 0_usize;
    while k < unit.len() {
        let h = slice.get(k).copied().unwrap_or(0);
        let u = unit.get(k).copied().unwrap_or(0);
        if low(h) != u {
            return false;
        }
        k = k.saturating_add(1);
    }
    true
}

/// The first place at or after `from` where `hay` holds `unit`.
#[inline]
pub fn find(hay: &[u8], from: usize, unit: &[u8]) -> Option<usize> {
    let Some(&first_u) = unit.first() else {
        return (from <= hay.len()).then_some(from);
    };
    let limit = hay.len().checked_sub(unit.len())?;
    let mut at = from;
    while at <= limit {
        let byte = hay.get(at).copied().unwrap_or(0);
        if low(byte) == first_u && (unit.len() == 1 || here(hay, at, unit)) {
            return Some(at);
        }
        at = at.saturating_add(1);
    }
    None
}

/// The last place where `hay` holds `unit` and ends at or before `until`.
#[inline]
pub fn find_back(hay: &[u8], until: usize, unit: &[u8]) -> Option<usize> {
    let until = until.min(hay.len());
    let Some(&first_u) = unit.first() else {
        return Some(until);
    };
    let mut at = until.checked_sub(unit.len())?;
    loop {
        let byte = hay.get(at).copied().unwrap_or(0);
        if low(byte) == first_u && (unit.len() == 1 || here(hay, at, unit)) {
            return Some(at);
        }
        at = at.checked_sub(1)?;
    }
}

/// Whether `hay` holds the UTF-8 characters of `needle` in order.
pub fn in_order(hay: &[u8], needle: &[u8]) -> bool {
    let (mut at, mut i) = (0_usize, 0_usize);
    while i < needle.len() {
        let j = unit_end(needle, i);
        let unit = needle.get(i..j).unwrap_or(&[]);
        match find(hay, at, unit) {
            Some(found) => at = found.saturating_add(unit.len()),
            None => return false,
        }
        i = j;
    }
    true
}

/// The first byte offset where `hay` holds `needle` as one contiguous run.
#[inline]
pub fn run_at(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    find(hay, 0, needle)
}

/// Where the last name begins in `path`; a folder's path ends with `/`,
/// which is part of its name.
#[inline]
pub fn name_at(path: &[u8]) -> usize {
    let bare = path.strip_suffix(b"/").unwrap_or(path);
    let mut i = bare.len();
    while i > 0 {
        i = i.saturating_sub(1);
        if bare.get(i).copied() == Some(b'/') {
            return i.saturating_add(1);
        }
    }
    0
}

/// The class of `hay` (whose name begins at `name`) for lowercase `needle`,
/// alongside the number of scan passes performed over `hay` / `tail`
/// (always at most 4 <= [`MAX_PASSES_PER_CANDIDATE`], K4).
pub fn class_passes(hay: &[u8], name: usize, needle: &[u8], runs: bool) -> (Option<Class>, usize) {
    let name = name.min(hay.len());
    let tail = hay.get(name..).unwrap_or(&[]);
    let mut passes = 1_usize;
    let first_run = if runs {
        let found = run_at(hay, needle);
        if found.is_none() {
            return (None, passes);
        }
        found
    } else {
        if !in_order(hay, needle) {
            return (None, passes);
        }
        passes = passes.saturating_add(1);
        run_at(hay, needle)
    };
    let Some(at) = first_run else {
        passes = passes.saturating_add(1);
        let found = if in_order(tail, needle) {
            Class::NameOrder
        } else {
            Class::PathOrder
        };
        return (Some(found), passes);
    };
    passes = passes.saturating_add(1);
    if here(tail, 0, needle) {
        let found = if tail.len() == needle.len() {
            Class::Exact
        } else {
            Class::Prefix
        };
        return (Some(found), passes);
    }
    if at >= name {
        return (Some(Class::NameRun), passes);
    }
    passes = passes.saturating_add(1);
    let found = if run_at(tail, needle).is_some() {
        Class::NameRun
    } else if at == 0 {
        Class::PathPrefix
    } else {
        Class::PathRun
    };
    (Some(found), passes)
}

/// The class of `hay` (whose name begins at `name`) for lowercase `needle`.
#[inline]
pub fn class_bytes(hay: &[u8], name: usize, needle: &[u8], runs: bool) -> Option<Class> {
    class_passes(hay, name, needle, runs).0
}

/// The bytes of `hay` that matched lowercase `needle` for `class`, as
/// non-overlapping byte ranges in order. A run is one range; letters in
/// order are matched from the end so they gather at the file's name.
pub fn marks_bytes(
    hay: &[u8],
    name: usize,
    needle: &[u8],
    class: Class,
    out: &mut Vec<(usize, usize)>,
) {
    out.clear();
    if needle.is_empty() {
        return;
    }
    let name = name.min(hay.len());
    let from = match class {
        Class::Exact | Class::Prefix | Class::NameRun | Class::NameOrder => name,
        Class::PathPrefix | Class::PathRun | Class::PathOrder => 0,
    };
    let text = hay.get(from..).unwrap_or(&[]);
    match class {
        Class::Exact | Class::Prefix | Class::NameRun | Class::PathPrefix | Class::PathRun => {
            if let Some(at) = run_at(text, needle) {
                let start = from.saturating_add(at);
                out.push((start, start.saturating_add(needle.len())));
            }
        }
        Class::NameOrder | Class::PathOrder => {
            let mut until = text.len();
            let mut j = needle.len();
            while j > 0 {
                let mut i = j.saturating_sub(1);
                while i > 0 && !first(needle.get(i).copied().unwrap_or(0)) {
                    i = i.saturating_sub(1);
                }
                let unit = needle.get(i..j).unwrap_or(&[]);
                let Some(at) = find_back(text, until, unit) else {
                    out.clear();
                    return;
                };
                let a = from.saturating_add(at);
                let b = a.saturating_add(unit.len());
                match out.last_mut() {
                    Some(last) if last.0 == b => last.0 = a,
                    _ => out.push((a, b)),
                }
                until = at;
                j = i;
            }
            out.reverse();
        }
    }
}
