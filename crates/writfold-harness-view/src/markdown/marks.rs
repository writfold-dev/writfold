//! Where the marks inside a line start and end. Nothing here draws.
//!
//! A search for what closes a mark walks on from the mark, over code and
//! addresses, to the first place that closes it. What it finds depends only
//! on where it stands, so each kind of search is answered once for every
//! place, from the end back, the first time it is asked. A line of marks
//! that never close is then read a fixed number of times, not once a mark.
use std::collections::HashMap;

/// Count bytes looked at, for the test that holds reading to the line's
/// length.
pub(super) fn looked(bytes: usize) {
    #[cfg(test)]
    count::add(bytes);
    #[cfg(not(test))]
    let _ = bytes;
}

#[cfg(test)]
pub(super) mod count {
    use std::cell::Cell;

    thread_local!(static SEEN: Cell<usize> = const { Cell::new(0) });

    pub(super) fn add(bytes: usize) {
        SEEN.with(|seen| seen.set(seen.get().saturating_add(bytes)));
    }

    pub(in crate::markdown) fn take() -> usize {
        SEEN.with(|seen| seen.replace(0))
    }
}

/// Whether the `count` bytes from `at` are all `mark`.
pub(super) fn repeats(text: &str, at: usize, mark: u8, count: usize) -> bool {
    let found = text.as_bytes().get(at..at.saturating_add(count));
    found.is_some_and(|found| found.iter().all(|b| *b == mark))
}

/// How many times the byte at `at` stands there in a row.
pub(super) fn run(text: &str, at: usize) -> usize {
    let bytes = text.as_bytes();
    let first = bytes.get(at);
    let count = (bytes.iter().skip(at))
        .take_while(|b| Some(*b) == first)
        .count();
    looked(count);
    count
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

/// The punctuation and marks that close what stands around an address.
fn trailing(byte: u8) -> bool {
    matches!(
        byte,
        b'*' | b'_' | b'.' | b',' | b';' | b':' | b'!' | b'?' | b')' | b']' | b'\'' | b'"'
    )
}

#[derive(Debug, Eq, PartialEq)]
pub(super) enum Address {
    /// The byte after its `)`.
    Ends(usize),
    /// Text to come may finish it.
    Open,
    None,
}

#[derive(Debug, Eq, PartialEq)]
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

/// Where a search ends, and whether it passed an open tick, which could
/// still take in what was found.
type Found = (Option<usize>, bool);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Sought {
    /// The `**` or `***` that closes bold.
    Bold(usize),
    /// The `*` or `_` that closes an emphasis.
    Emphasis(char),
    /// The `]` that closes a `[`.
    Bracket,
}

/// The answers about one part of a line: the text up to its end, asked
/// from `from` on.
pub(super) struct Index<'a> {
    text: &'a str,
    from: usize,
    /// For each byte, when it is a tick: the ticks that stand from it, and
    /// the end of the run that closes them.
    ticks: Vec<(usize, Option<usize>)>,
    /// For each byte: where an address that goes through it ends.
    urls: Vec<usize>,
    /// For each byte: the first space or unpaired `)` from it, or the end.
    parens: Vec<usize>,
    searches: HashMap<Sought, Vec<Found>>,
}

impl<'a> Index<'a> {
    pub(super) fn new(text: &'a str, from: usize) -> Self {
        Index {
            text,
            from,
            ticks: Vec::new(),
            urls: Vec::new(),
            parens: Vec::new(),
            searches: HashMap::new(),
        }
    }

    /// The part's text: the line up to the part's end.
    pub(super) fn text(&self) -> &'a str {
        self.text
    }

    /// The bytes asked about, from the last to the first.
    fn back(&self) -> impl Iterator<Item = (usize, u8)> + use<'a> {
        let part = self.text.as_bytes().get(self.from..).unwrap_or_default();
        looked(part.len());
        let from = self.from;
        (part.iter().enumerate().rev()).map(move |(at, b)| (from.saturating_add(at), *b))
    }

    fn slot<T: Copy>(&self, table: &[T], at: usize) -> Option<T> {
        table.get(at.checked_sub(self.from)?).copied()
    }

    /// The run of ticks at `at`, and the end of the run that closes it.
    pub(super) fn code(&mut self, at: usize) -> (usize, Option<usize>) {
        if self.ticks.is_empty() {
            self.ticks = self.tick_table();
        }
        self.slot(&self.ticks, at).unwrap_or((0, None))
    }

    fn tick_table(&self) -> Vec<(usize, Option<usize>)> {
        let mut table = vec![(0, None); self.text.len().saturating_sub(self.from)];
        // For each length, the end of the first whole run after here.
        let mut later = HashMap::new();
        let (mut run, mut end) = (0_usize, 0_usize);
        for (at, byte) in self.back() {
            if byte != b'`' {
                run = 0;
                continue;
            }
            if run == 0 {
                end = at.saturating_add(1);
            }
            run = run.saturating_add(1);
            if let Some(slot) = table.get_mut(at.saturating_sub(self.from)) {
                *slot = (run, later.get(&run).copied());
            }
            let head = at.checked_sub(1).and_then(|p| self.text.as_bytes().get(p));
            if at == self.from || head != Some(&b'`') {
                later.insert(run, end);
            }
        }
        table
    }

    /// Where the bare address that starts at `at` ends: at a space, without
    /// the punctuation and marks that close what stands around it.
    pub(super) fn url(&mut self, at: usize) -> Option<usize> {
        let rest = self.text.get(at..)?;
        if !rest.starts_with("http://") && !rest.starts_with("https://") {
            return None;
        }
        if self.urls.is_empty() {
            self.urls = self.url_table();
        }
        self.slot(&self.urls, at)
    }

    fn url_table(&self) -> Vec<usize> {
        // The end without its trailing marks, for an end at each byte.
        let part = self.text.as_bytes().get(self.from..).unwrap_or_default();
        looked(part.len());
        let mut kept = self.from;
        let mut trimmed = vec![kept];
        for (at, byte) in part.iter().enumerate() {
            if !trailing(*byte) {
                kept = self.from.saturating_add(at).saturating_add(1);
            }
            trimmed.push(kept);
        }
        let trim = |end: usize| {
            let at = end.saturating_sub(self.from);
            trimmed.get(at).copied().unwrap_or(end)
        };
        let mut table = vec![0; part.len()];
        let mut end = trim(self.text.len());
        for (at, _) in self.back() {
            let letter = self.text.get(at..).and_then(|rest| rest.chars().next());
            if letter.is_some_and(|c| c.is_whitespace() || matches!(c, '<' | '>' | '`')) {
                end = trim(at);
            }
            if let Some(slot) = table.get_mut(at.saturating_sub(self.from)) {
                *slot = end;
            }
        }
        table
    }

    /// `(address)` at `at`: no space in it, its own brackets paired.
    pub(super) fn address(&mut self, at: usize) -> Address {
        match self.text.as_bytes().get(at) {
            Some(b'(') => {}
            Some(_) => return Address::None,
            None => return Address::Open,
        }
        if self.parens.is_empty() {
            self.parens = self.paren_table();
        }
        let first = at.saturating_add(1);
        let stop = self.slot(&self.parens, first).unwrap_or(self.text.len());
        match self.text.as_bytes().get(stop) {
            None => Address::Open,
            Some(b')') if stop > first => Address::Ends(stop.saturating_add(1)),
            Some(_) => Address::None,
        }
    }

    fn paren_table(&self) -> Vec<usize> {
        let len = self.text.len();
        let mut table = vec![len; len.saturating_sub(self.from)];
        for (at, byte) in self.back() {
            let next = |from: usize| self.slot(&table, from).unwrap_or(len);
            let stop = match byte {
                b')' => at,
                b if b.is_ascii_whitespace() => at,
                b'(' => {
                    let inner = next(at.saturating_add(1));
                    match self.text.as_bytes().get(inner) {
                        Some(b')') => next(inner.saturating_add(1)),
                        _ => inner,
                    }
                }
                _ => next(at.saturating_add(1)),
            };
            if let Some(slot) = table.get_mut(at.saturating_sub(self.from)) {
                *slot = stop;
            }
        }
        table
    }

    /// Where a search goes from `at` when `at` does not end it, and whether
    /// it passed an open tick there.
    fn step(&mut self, sought: Sought, at: usize) -> (usize, bool) {
        let one = at.saturating_add(1);
        match self.text.as_bytes().get(at) {
            Some(b'`') => {
                let (ticks, end) = self.code(at);
                (end.unwrap_or(at.saturating_add(ticks)), end.is_none())
            }
            Some(b'h') if matches!(sought, Sought::Emphasis(_)) => {
                (self.url(at).unwrap_or(one), false)
            }
            Some(b']') if matches!(sought, Sought::Emphasis(_)) => match self.address(one) {
                Address::Ends(end) => (end, false),
                _ => (one, false),
            },
            _ => (one, false),
        }
    }

    /// Whether the search ends at `at`.
    fn ends(&self, sought: Sought, at: usize) -> bool {
        let byte = self.text.as_bytes().get(at);
        match sought {
            Sought::Bold(stars) => {
                let head = at.checked_sub(1).and_then(|p| self.text.as_bytes().get(p));
                repeats(self.text, at, b'*', stars) && !head.is_some_and(u8::is_ascii_whitespace)
            }
            Sought::Emphasis(mark) => {
                byte.is_some_and(|b| char::from(*b) == mark) && closes(self.text, at, mark)
            }
            Sought::Bracket => byte == Some(&b']'),
        }
    }

    /// The first place the walk from `at` ends.
    fn search(&mut self, sought: Sought, at: usize) -> Found {
        if !self.searches.contains_key(&sought) {
            let table = self.search_table(sought);
            self.searches.insert(sought, table);
        }
        let table = self.searches.get(&sought);
        let found = table.and_then(|table| self.slot(table, at));
        found.unwrap_or((None, false))
    }

    fn search_table(&mut self, sought: Sought) -> Vec<Found> {
        let from = self.from;
        let mut table = vec![(None, false); self.text.len().saturating_sub(from)];
        let get = |table: &[Found], at: usize| {
            let found = table.get(at.saturating_sub(from)).copied();
            found.unwrap_or((None, false))
        };
        for (at, byte) in self.back() {
            let found = if self.ends(sought, at) {
                (Some(at), false)
            } else if sought == Sought::Bracket && byte == b'[' {
                // Over the pair this opens, then on.
                match get(&table, at.saturating_add(1)) {
                    (Some(close), open) => {
                        let (found, later) = get(&table, close.saturating_add(1));
                        (found, open || later)
                    }
                    none => none,
                }
            } else {
                let (next, passed) = self.step(sought, at);
                let (found, open) = get(&table, next);
                (found, open || passed)
            };
            if let Some(slot) = table.get_mut(at.saturating_sub(from)) {
                *slot = found;
            }
        }
        table
    }

    /// Where the number of `stars` that closes the one at `at` starts.
    pub(super) fn bold(&mut self, at: usize, stars: usize) -> Found {
        let first = at.saturating_add(stars);
        let byte = self.text.as_bytes().get(first);
        if byte.is_none_or(u8::is_ascii_whitespace) {
            return (None, false);
        }
        // Nothing closes where it opens.
        let (next, passed) = self.step(Sought::Bold(stars), first);
        let (found, open) = self.search(Sought::Bold(stars), next);
        (found, open || passed)
    }

    /// Where the mark that closes the emphasis opened at `at` is. Code and
    /// addresses hold no mark.
    pub(super) fn emphasis(&mut self, at: usize, mark: char) -> Found {
        self.search(Sought::Emphasis(mark), at.saturating_add(1))
    }

    /// `[text](address)` at `at`. An image (`![`) is none.
    pub(super) fn link(&mut self, at: usize) -> Link {
        if before(self.text, at) == Some('!') {
            return Link::None;
        }
        let (close, open) = self.search(Sought::Bracket, at.saturating_add(1));
        let Some(close) = close else {
            return Link::Open;
        };
        match self.address(close.saturating_add(1)) {
            Address::Ends(end) if close > at.saturating_add(1) => Link::Whole { close, end, open },
            Address::Open => Link::Open,
            _ => Link::None,
        }
    }
}
