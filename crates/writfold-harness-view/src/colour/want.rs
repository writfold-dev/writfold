//! What is to be coloured, and the colouring of it.
//!
//! A diff is coloured from the whole text before and after, so that a row
//! inside a long comment or string is coloured as one. The rows say what
//! changed; the file says what stands around it.
use super::{Language, Painted, tone, work};
use crate::{drawn, markdown, tab};
use writfold_syntax::highlight;

/// What one block or box would have coloured.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Want {
    /// An edit's numbered rows; the file holds the text after it.
    Edit { path: String, rows: Vec<String> },
    /// A box's `- old` and `+ new` rows; the file holds the text before.
    Change { path: String, rows: Vec<String> },
    /// Fenced blocks of a text as it is drawn: the piece that starts at byte
    /// `at` of it, from the first of them to the end of the last.
    Fences { at: usize, text: String },
}

/// How one character of a text is drawn.
type Show = fn(char) -> String;

/// One replacement: where its text stands in the text that is known, what
/// stands there, and what stands there in the other one.
struct Swap {
    at: usize,
    known: String,
    other: String,
}

impl Want {
    /// The file whose text [`Want::paint`] is to be given.
    pub fn path(&self) -> Option<&str> {
        match self {
            Want::Edit { path, .. } | Want::Change { path, .. } => Some(path),
            Want::Fences { .. } => None,
        }
    }

    /// The language of a want that can be coloured at all.
    fn language(&self) -> Option<Language> {
        self.path().and_then(Language::of_path)
    }

    /// The lines of code, coloured. `file` is the text of [`Want::path`],
    /// when there is one to read: rows it does not hold stay plain.
    pub fn paint(&self, file: Option<&str>) -> Painted {
        let mut painted = Painted::default();
        match self {
            Want::Fences { text, .. } => fences(text, &mut painted),
            Want::Edit { rows, .. } => {
                if let (Some(language), Some(after)) = (self.language(), file) {
                    edit(language, after, rows, &mut painted);
                }
            }
            Want::Change { rows, .. } => {
                if let Some(language) = self.language() {
                    change(language, file.unwrap_or_default(), rows, &mut painted);
                }
            }
        }
        painted.index();
        painted
    }
}

/// The rows as the runs of removed and then added ones: each pair is one
/// replacement, with the number of its first row.
fn pairs<'a>(
    rows: impl Iterator<Item = (usize, char, &'a str)>,
) -> Vec<(usize, Vec<&'a str>, Vec<&'a str>)> {
    let mut out: Vec<(usize, Vec<&str>, Vec<&str>)> = Vec::new();
    let mut adding = true;
    for (number, sign, text) in rows {
        let added = sign == '+';
        if !added && adding {
            out.push((number, Vec::new(), Vec::new()));
        }
        adding = added;
        if out.is_empty() {
            out.push((number, Vec::new(), Vec::new()));
        }
        if let Some((first, old, new)) = out.last_mut() {
            if added && new.is_empty() {
                *first = number;
            }
            if added {
                new.push(text)
            } else {
                old.push(text)
            }
        }
    }
    out
}

/// The byte where line `number` of `text` starts, counted from 1.
fn line_at(text: &str, number: usize) -> Option<usize> {
    match number {
        0 => None,
        1 => Some(0),
        _ => (text.match_indices('\n'))
            .nth(number.saturating_sub(2))
            .map(|(at, _)| at.saturating_add(1)),
    }
}

fn edit(language: Language, after: &str, rows: &[String], painted: &mut Painted) {
    let numbered = rows.iter().filter_map(|row| {
        let (number, rest) = row.split_once(' ')?;
        let sign = rest.chars().next().filter(|s| matches!(s, '-' | '+'))?;
        Some((
            number.parse().ok()?,
            sign,
            rest.get(2..).unwrap_or_default(),
        ))
    });
    let mut swaps = Vec::new();
    for (number, old, new) in pairs(numbered) {
        let raw = |lines: &[&str]| lines.join("\n").replace(tab::CELLS, "\t");
        let (mut other, mut known) = (raw(&old), raw(&new));
        let Some(start) = line_at(after, number) else {
            return;
        };
        let at = if new.is_empty() {
            other.push('\n');
            start
        } else {
            // A row may be the rest of a line: the text is looked for from
            // the line's start, and has to begin within it.
            let rest = after.get(start..).unwrap_or_default();
            let within = rest.find('\n').unwrap_or(rest.len());
            match rest.find(&known) {
                Some(found) if found <= within => start.saturating_add(found),
                _ => return,
            }
        };
        if old.is_empty() {
            known.push('\n');
        }
        swaps.push(Swap { at, known, other });
    }
    both(language, after, swaps, drawn_output, painted);
}

fn change(language: Language, before: &str, rows: &[String], painted: &mut Painted) {
    let signed = rows.iter().filter_map(|row| {
        let sign = row.chars().next().filter(|s| matches!(s, '-' | '+'))?;
        Some((0, sign, row.get(2..).unwrap_or_default()))
    });
    let mut swaps = Vec::new();
    for (_, old, new) in pairs(signed) {
        let (known, other) = (old.join("\n"), new.join("\n"));
        // A new file has no rows that go: its text is the rows themselves.
        let at = match (old.is_empty(), before.find(&known)) {
            (false, Some(at)) => at,
            (true, _) if before.is_empty() => 0,
            _ => return,
        };
        swaps.push(Swap { at, known, other });
    }
    // Here the known text is the old one, so it is drawn first.
    let (after, moved) = swapped(before, &swaps);
    let (old, new) = (highlight(before, language), highlight(&after, language));
    for (swap, to) in swaps.iter().zip(moved) {
        snippet(
            (before, &old),
            (swap.at, swap.known.trim_end_matches('\n')),
            shown_box,
            painted,
        );
        snippet(
            (&after, &new),
            (to, swap.other.trim_end_matches('\n')),
            shown_box,
            painted,
        );
    }
}

/// `known` with every swap made, and where each new text stands in it.
fn swapped(known: &str, swaps: &[Swap]) -> (String, Vec<usize>) {
    let mut order: Vec<usize> = (0..swaps.len()).collect();
    order.sort_by_key(|n| swaps.get(*n).map_or(0, |swap| swap.at));
    let mut out = String::new();
    let mut moved = vec![0; swaps.len()];
    let mut from = 0;
    for n in order {
        let Some(swap) = swaps.get(n) else { continue };
        out.push_str(known.get(from..swap.at).unwrap_or_default());
        if let Some(to) = moved.get_mut(n) {
            *to = out.len();
        }
        out.push_str(&swap.other);
        from = swap.at.saturating_add(swap.known.len()).max(from);
    }
    out.push_str(known.get(from..).unwrap_or_default());
    (out, moved)
}

/// An edit's rows: the removed ones from the text before, then the added
/// ones from the text after, which is the known one.
fn both(language: Language, after: &str, swaps: Vec<Swap>, show: Show, painted: &mut Painted) {
    let (before, moved) = swapped(after, &swaps);
    let (old, new) = (highlight(&before, language), highlight(after, language));
    for (swap, to) in swaps.iter().zip(moved) {
        let gone = swap.other.strip_suffix('\n').unwrap_or(&swap.other);
        let came = swap.known.strip_suffix('\n').unwrap_or(&swap.known);
        if !swap.other.is_empty() {
            snippet((&before, &old), (to, gone), show, painted);
        }
        if !swap.known.is_empty() {
            snippet((after, &new), (swap.at, came), show, painted);
        }
    }
}

/// The lines of `piece`, which stands at `at` of `whole`, as they are drawn
/// and with `whole`'s spans over them.
fn snippet(
    (whole, spans): (&str, &[writfold_syntax::Span]),
    (at, piece): (usize, &str),
    show: Show,
    painted: &mut Painted,
) {
    let mut start = at;
    for line in piece.split('\n') {
        let end = start.saturating_add(line.len()).min(whole.len());
        // Where each byte of the line stands once it is drawn.
        let mut text = String::new();
        let mut places = Vec::with_capacity(line.len().saturating_add(1));
        for letter in line.chars() {
            places.extend(std::iter::repeat_n(text.len(), letter.len_utf8()));
            text.push_str(&show(letter));
        }
        places.push(text.len());
        let from = spans.partition_point(|span| span.end <= start);
        let marks = (spans.iter().skip(from))
            .take_while(|span| span.start < end)
            .filter_map(|span| {
                let a = places.get(span.start.saturating_sub(start))?;
                let b = places.get(span.end.min(end).saturating_sub(start))?;
                Some((*a, *b, tone(span.class)))
            })
            .collect();
        painted.lines.push((text, marks));
        start = end.saturating_add(1);
    }
}

fn drawn_output(letter: char) -> String {
    drawn::output(letter.encode_utf8(&mut [0; 4]))
}

fn shown_box(letter: char) -> String {
    crate::decide::escape(letter.encode_utf8(&mut [0; 4]))
}

fn shown_tab(letter: char) -> String {
    match letter {
        '\t' => tab::CELLS.to_owned(),
        _ => letter.to_string(),
    }
}

/// How far into a growing text the fences have been followed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Followed {
    /// The bytes of the whole lines read.
    read: usize,
    /// The bytes looked through for the end of a line: a line that arrives
    /// in many pieces is searched once.
    looked: usize,
    /// The fence that is open: where its first line starts, and whether its
    /// language is coloured.
    open: Option<(markdown::Fence, usize, bool)>,
}

impl Followed {
    /// Read the lines of `text` that are new; the last one counts once it
    /// has its end, or once the text is `ended`. What stands from the first
    /// to the last of the fenced blocks that closed in them and are
    /// coloured, and where.
    pub(crate) fn closed(&mut self, text: &str, ended: bool) -> Option<(usize, usize)> {
        // A text that got shorter is another text.
        if text.len() < self.looked {
            *self = Followed::default();
        }
        let mut found: Option<(usize, usize)> = None;
        while self.read < text.len() {
            let new = text.get(self.looked..).unwrap_or_default();
            work::count(new.find('\n').map_or(new.len(), |n| n.saturating_add(1)));
            let (end, next) = match new.find('\n') {
                Some(n) => {
                    let end = self.looked.saturating_add(n);
                    (end, end.saturating_add(1))
                }
                None if ended => (text.len(), text.len()),
                None => {
                    self.looked = text.len();
                    break;
                }
            };
            let line = text.get(self.read..end).unwrap_or_default();
            match self.open {
                Some((fence, start, coloured)) if markdown::closes(line, fence) => {
                    self.open = None;
                    if coloured {
                        found = Some((found.map_or(start, |(first, _)| first), end));
                    }
                }
                Some(_) => {}
                None => {
                    self.open = markdown::opens(line)
                        .map(|(fence, info)| (fence, self.read, Language::named(info).is_some()));
                }
            }
            (self.read, self.looked) = (next, next);
        }
        found
    }
}

/// Each closed fenced block of a known language, as written.
fn blocks(text: &str) -> Vec<(Language, Vec<&str>)> {
    let mut out = Vec::new();
    let mut open: Option<(markdown::Fence, Option<Language>, Vec<&str>)> = None;
    for line in text.split('\n') {
        match open.take() {
            Some((fence, language, lines)) if markdown::closes(line, fence) => {
                out.extend(language.map(|language| (language, lines)));
            }
            Some((fence, language, mut lines)) => {
                lines.push(line);
                open = Some((fence, language, lines));
            }
            None => {
                open = (markdown::opens(line))
                    .map(|(fence, info)| (fence, Language::named(info), Vec::new()));
            }
        }
    }
    out
}

fn fences(text: &str, painted: &mut Painted) {
    for (language, lines) in blocks(text) {
        let code = lines.join("\n").replace(tab::CELLS, "\t");
        let spans = highlight(&code, language);
        snippet((&code, &spans), (0, &code), shown_tab, painted);
    }
}
