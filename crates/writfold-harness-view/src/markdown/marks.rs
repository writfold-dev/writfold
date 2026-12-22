//! Where the marks inside a line start and end. Nothing here draws.

/// The run of ticks at `at` in `text`, and the end of the run that closes it.
pub(super) fn code(text: &str, at: usize) -> (usize, Option<usize>) {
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
pub(super) fn run(text: &str, at: usize) -> usize {
    let bytes = text.as_bytes();
    let first = bytes.get(at);
    (bytes.iter().skip(at))
        .take_while(|b| Some(*b) == first)
        .count()
}

/// Where the bare address that starts at `at` ends: at a space, without
/// the punctuation and marks that close what stands around it.
pub(super) fn url(text: &str, at: usize) -> Option<usize> {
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
pub(super) fn bold(text: &str, at: usize, stars: usize) -> (Option<usize>, bool) {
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

/// Whether the `*` or `_` at `at` can open an emphasis: one mark, no letter
/// or digit before it and one after it. At the text's end what follows is
/// not known, so it still can.
pub(super) fn opens(text: &str, at: usize, mark: char) -> bool {
    !before(text, at).is_some_and(|c| c == mark || c.is_alphanumeric())
        && after(text, at).is_none_or(char::is_alphanumeric)
}

fn closes(text: &str, at: usize, mark: char) -> bool {
    before(text, at).is_some_and(char::is_alphanumeric)
        && !after(text, at).is_some_and(|c| c == mark || c.is_alphanumeric())
}

/// Where the mark that closes the emphasis opened at `at` is, and whether
/// an open tick was passed. Code and addresses hold no mark.
pub(super) fn emphasis(text: &str, at: usize, mark: char) -> (Option<usize>, bool) {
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

pub(super) enum Link {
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
pub(super) fn link(text: &str, at: usize) -> Link {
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
