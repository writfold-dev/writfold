//! The memoised searches of [`marks`] against one plain walk for each
//! question, and how many bytes a line of marks is read.
use super::*;
use crate::markdown::{
    inline,
    marks::{Index, count},
};

/// Lines of marks, spaces and addresses.
fn line(seed: u64) -> String {
    const PIECES: [&str; 30] = [
        "*", "**", "***", "_", "`", "``", "```", "[", "]", "](", "(", ")", " ", " ", "a", "b ",
        "x", "!", ".", "h", "http://", "a*", "*a", " *", "[a", "a](", "u)", "界", "<", "\t",
    ];
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    (0..2 + seed % 24)
        .filter_map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            PIECES.get(usize::try_from(state % 30).ok()?)
        })
        .copied()
        .collect()
}

#[test]
fn a_memoised_search_finds_what_a_plain_one_does() {
    for seed in 1..3_000_u64 {
        let line = line(seed);
        // The whole line, and a part that ends inside it, asked from a
        // place inside it: what the marks inside a mark see.
        for (from, to) in [(0, line.len()), (line.len() / 4, line.len() * 3 / 4)] {
            let (Some(text), true) = (line.get(..to), line.is_char_boundary(from)) else {
                continue;
            };
            let mut index = Index::new(text, from);
            for (at, byte) in text.bytes().enumerate().skip(from) {
                let told = |found: (Option<usize>, bool)| format!("{line:?} at {at}: {found:?}");
                match byte {
                    b'`' => assert_eq!(index.code(at), code(text, at), "{line:?} at {at}"),
                    b'h' => assert_eq!(index.url(at), url(text, at), "{line:?} at {at}"),
                    b'*' | b'_' => {
                        for stars in [2, 3] {
                            let (got, want) = (index.bold(at, stars), bold(text, at, stars));
                            assert_eq!(got, want, "{stars}: {}", told(want));
                        }
                        let mark = char::from(byte);
                        let (got, want) = (index.emphasis(at, mark), emphasis(text, at, mark));
                        assert_eq!(got, want, "{}", told(want));
                    }
                    b'[' => {
                        let got = format!("{:?}", index.link(at));
                        assert_eq!(got, format!("{:?}", link(text, at)), "{line:?} at {at}");
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Lines that open marks and never close them, close them far off, or
/// nest them, each made of `count` pieces.
fn hostile(count: usize) -> Vec<String> {
    let repeated = [
        "**a ",
        "***a ",
        "*a ",
        "_a ",
        "[a ",
        "[a](",
        "[a](b ",
        "](",
        "*a ](",
        "_a ](",
        "**a",
        "*",
        "_",
        "[",
        "`",
        "`a` ",
        "*a* ",
        "a** ",
        "http://",
        "http://!",
        "**a *b _c [d ",
    ];
    let mut lines: Vec<String> = repeated.iter().map(|piece| piece.repeat(count)).collect();
    // Ticks of many lengths, none closing another.
    let lengths = (1..).map(|n| format!("{}a ", "`".repeat(n)));
    let mut ticks = String::new();
    for run in lengths {
        if ticks.len() >= count * 4 {
            break;
        }
        ticks.push_str(&run);
    }
    lines.push(ticks);
    // Pairs whose closer is far, one inside another.
    lines.push(format!("{}a{}", "[".repeat(count), "](u)".repeat(count)));
    lines.push(format!(
        "[**a *b _c {} c_ b* a**](u)",
        "**d *e _f [g ".repeat(count)
    ));
    lines.push(format!(
        "{}{}",
        "*a [".repeat(count),
        "](u) b*".repeat(count)
    ));
    lines
}

/// The bytes looked at to lay a line out, wrap it and ask where it can be
/// taken up again are a small multiple of its length, at any length.
#[test]
fn a_line_is_read_a_fixed_number_of_times() {
    for pieces in [500, 4_000] {
        for line in hostile(pieces) {
            for draw in [Draw::Full, Draw::Marks] {
                count::take();
                let laid = inline::lay(&line, Tone::Plain, draw);
                for (start, _) in laid.wrap(room(40, draw)) {
                    laid.safe(&line, start);
                }
                let looked = count::take();
                let start: String = line.chars().take(24).collect();
                assert!(
                    looked <= line.len() * 40,
                    "{looked} bytes for {} of {start:?}",
                    line.len()
                );
            }
        }
    }
}

/// Deeper than any answer goes, marks stay as written and the stack holds.
#[test]
fn marks_are_drawn_only_so_deep() {
    let line = format!("{}a{}", "[".repeat(100_000), "](u)".repeat(100_000));
    let laid = inline::lay(&line, Tone::Plain, Draw::Full);
    assert!(!laid.wrap(room(40, Draw::Full)).is_empty());
    let shallow = format!("{}a{}", "[".repeat(3), "](u)".repeat(3));
    assert_eq!(drawn(&shallow, 40, Draw::Full), ["a {u} {u} {u}"]);
    let deep = format!("{}a{}", "[".repeat(12), "](u)".repeat(12));
    assert!(drawn(&deep, 200, Draw::Full)[0].starts_with("[[[a](u)"));
}

// The plain walks.

/// The run of ticks at `at` in `text`, and the end of the run that closes it.
fn code(text: &str, at: usize) -> (usize, Option<usize>) {
    let ticks = run(text, at);
    let mut from = at.saturating_add(ticks);
    while let Some(next) = text.get(from..).and_then(|rest| rest.find('`')) {
        let start = from.saturating_add(next);
        let found = run(text, start);
        from = start.saturating_add(found);
        if found == ticks {
            return (ticks, Some(from));
        }
    }
    (ticks, None)
}

/// How many times the byte at `at` stands there in a row.
fn run(text: &str, at: usize) -> usize {
    let bytes = text.as_bytes();
    let first = bytes.get(at);
    (bytes.iter().skip(at))
        .take_while(|b| Some(*b) == first)
        .count()
}

/// Where the bare address that starts at `at` ends: at a space, without
/// the punctuation and marks that close what stands around it.
fn url(text: &str, at: usize) -> Option<usize> {
    let rest = text.get(at..)?;
    if !rest.starts_with("http://") && !rest.starts_with("https://") {
        return None;
    }
    let whole = rest
        .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '`'))
        .map_or(rest, |end| rest.get(..end).unwrap_or(rest));
    let trimmed =
        whole.trim_end_matches(['*', '_', '.', ',', ';', ':', '!', '?', ')', ']', '\'', '"']);
    Some(at.saturating_add(trimmed.len()))
}

/// Where the number of `stars` that closes the one at `at` starts, and
/// whether an open tick was passed, which could still take it in.
fn bold(text: &str, at: usize, stars: usize) -> (Option<usize>, bool) {
    let bytes = text.as_bytes();
    let first = at.saturating_add(stars);
    let (mut pos, mut open) = (first, false);
    if bytes.get(first).is_none_or(u8::is_ascii_whitespace) {
        return (None, false);
    }
    while let Some(byte) = bytes.get(pos) {
        if *byte == b'`' {
            let (ticks, end) = code(text, pos);
            open |= end.is_none();
            pos = end.unwrap_or(pos.saturating_add(ticks));
            continue;
        }
        let closing = *byte == b'*' && run(text, pos) >= stars;
        let before = pos.checked_sub(1).and_then(|p| bytes.get(p));
        if closing && pos > first && !before.is_some_and(u8::is_ascii_whitespace) {
            return (Some(pos), open);
        }
        pos = pos.saturating_add(1);
    }
    (None, open)
}

fn before(text: &str, at: usize) -> Option<char> {
    text.get(..at).and_then(|head| head.chars().next_back())
}

fn after(text: &str, at: usize) -> Option<char> {
    let tail = text.get(at.saturating_add(1)..);
    tail.and_then(|tail| tail.chars().next())
}

fn closes(text: &str, at: usize, mark: char) -> bool {
    before(text, at).is_some_and(char::is_alphanumeric)
        && !after(text, at).is_some_and(|c| c == mark || c.is_alphanumeric())
}

/// Where the mark that closes the emphasis opened at `at` is, and whether
/// an open tick was passed. Code and addresses hold no mark.
fn emphasis(text: &str, at: usize, mark: char) -> (Option<usize>, bool) {
    let (mut pos, mut open) = (at.saturating_add(1), false);
    while let Some(byte) = text.as_bytes().get(pos) {
        match byte {
            b'`' => {
                let (ticks, end) = code(text, pos);
                open |= end.is_none();
                pos = end.unwrap_or(pos.saturating_add(ticks));
                continue;
            }
            b'h' => {
                if let Some(end) = url(text, pos) {
                    pos = end;
                    continue;
                }
            }
            b']' => {
                if let Address::Ends(end) = address(text, pos.saturating_add(1)) {
                    pos = end;
                    continue;
                }
            }
            b if char::from(*b) == mark && closes(text, pos, mark) => return (Some(pos), open),
            _ => {}
        }
        pos = pos.saturating_add(1);
    }
    (None, open)
}

enum Address {
    /// The byte after its `)`.
    Ends(usize),
    /// Text to come may finish it.
    Open,
    None,
}

/// `(address)` at `at`: no space in it, its own brackets paired.
fn address(text: &str, at: usize) -> Address {
    match text.as_bytes().get(at) {
        Some(b'(') => {}
        Some(_) => return Address::None,
        None => return Address::Open,
    }
    let mut depth = 0_usize;
    for (pos, byte) in text.bytes().enumerate().skip(at.saturating_add(1)) {
        match byte {
            b'(' => depth = depth.saturating_add(1),
            b')' if depth > 0 => depth = depth.saturating_sub(1),
            b')' if pos > at.saturating_add(1) => return Address::Ends(pos.saturating_add(1)),
            b')' => return Address::None,
            b if b.is_ascii_whitespace() => return Address::None,
            _ => {}
        }
    }
    Address::Open
}

#[derive(Debug)]
#[allow(dead_code, reason = "read only as its `Debug` text")]
enum Link {
    /// Where its `]` is and the byte after its `)`; `open`: an open tick
    /// stands in its text.
    Whole {
        close: usize,
        end: usize,
        open: bool,
    },
    Open,
    None,
}

/// `[text](address)` at `at`. An image (`![`) is none.
fn link(text: &str, at: usize) -> Link {
    if before(text, at) == Some('!') {
        return Link::None;
    }
    let (mut pos, mut depth, mut open) = (at.saturating_add(1), 0_usize, false);
    while let Some(byte) = text.as_bytes().get(pos) {
        match byte {
            b'`' => {
                let (ticks, end) = code(text, pos);
                open |= end.is_none();
                pos = end.unwrap_or(pos.saturating_add(ticks));
                continue;
            }
            b'[' => depth = depth.saturating_add(1),
            b']' if depth > 0 => depth = depth.saturating_sub(1),
            b']' => {
                return match address(text, pos.saturating_add(1)) {
                    Address::Ends(end) if pos > at.saturating_add(1) => Link::Whole {
                        close: pos,
                        end,
                        open,
                    },
                    Address::Open => Link::Open,
                    _ => Link::None,
                };
            }
            _ => {}
        }
        pos = pos.saturating_add(1);
    }
    Link::Open
}
