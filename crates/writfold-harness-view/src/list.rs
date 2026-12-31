//! The list under the prompt (#847): the one component every command that
//! lists something uses. A pure reducer: rows and a key go in, the focus
//! moves or a row is picked. The rows are an input and nothing is read
//! here; the focus is a row's identity, never its number, so rows that
//! change between two keys do not move the target.
//!
//! ```text
//!   commands · enter runs · esc closes
//! ▸ /help     the commands and the keys
//!   /status   how this session is signed in
//!   … 8 more · type to filter
//! ```
//!
//! On a narrow terminal the right cell goes first, then the middle is cut
//! with `…`. No row wraps.
use crate::cells::{Room, cells, fit_line};
use crate::line::{Fill, Line, Tone};

/// The most rows shown at once.
pub const SHOWN: usize = 8;

/// One row.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Row {
    /// What a pick gives back: the row's identity.
    pub id: String,
    pub label: String,
    /// Byte ranges inside `label` that matched what was typed (#1685), in
    /// order and on char boundaries. Empty when nothing is highlighted.
    pub marks: Vec<(usize, usize)>,
    pub middle: String,
    pub right: String,
    /// Why the row cannot be picked; shown in the right cell's place.
    pub off: Option<String>,
}

/// A key the list takes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Key {
    Up,
    Down,
    PageUp,
    PageDown,
    Enter,
}

/// What Enter found.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Pick {
    /// The row with this identity.
    Row(String),
    /// A row that cannot be picked, and why.
    Off(String),
}

/// What stands around the rows.
#[derive(Clone, Copy, Debug, Default)]
pub struct Around<'a> {
    /// What Enter does, and the keys; none for a list inside a box.
    pub header: Option<&'a str>,
    /// How to reach the rows that are not shown: `type to filter`.
    pub more: &'a str,
}

/// The list's state: the row a key moved to and the row the last frame showed
/// in focus, by identity. Rows that arrive late move neither (#1703).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct List {
    focus: Option<String>,
    shown: Option<String>,
}

impl List {
    /// A list opened on the row `id`.
    pub fn on(id: String) -> Self {
        List {
            focus: Some(id),
            shown: None,
        }
    }

    /// The row moved to, by identity; none before a key moved.
    pub(crate) fn focused(&self) -> Option<&str> {
        self.focus.as_deref()
    }

    /// A frame with `rows` was drawn: its focus is held from here on.
    pub fn drawn(&mut self, rows: &[Row]) {
        if let Some(row) = self.at(rows).and_then(|at| rows.get(at)) {
            self.shown = Some(row.id.clone());
        }
    }

    /// Where the focus is among `rows`: the row moved to, else the row the
    /// last frame showed, else the first that can be picked, else the first.
    /// None when the row it showed is gone: another one takes the focus by a
    /// key, not by itself.
    pub fn at(&self, rows: &[Row]) -> Option<usize> {
        let of = |id: &Option<String>| {
            let id = id.as_ref()?;
            rows.iter().position(|row| row.id == *id)
        };
        let own = of(&self.focus).or_else(|| of(&self.shown));
        if own.is_none() && self.shown.is_some() {
            return None;
        }
        own.or_else(|| rows.iter().position(|row| row.off.is_none()))
            .or((!rows.is_empty()).then_some(0))
    }

    /// The row in focus, or why it cannot be picked.
    pub fn pick(&self, rows: &[Row]) -> Option<Pick> {
        let row = rows.get(self.at(rows)?)?;
        Some(match &row.off {
            Some(why) => Pick::Off(why.clone()),
            None => Pick::Row(row.id.clone()),
        })
    }

    /// One key. Only Enter gives something back.
    pub fn key(&mut self, key: Key, rows: &[Row]) -> Option<Pick> {
        let Some(at) = self.at(rows) else {
            // No row has the focus: a move gives it to the first.
            if key != Key::Enter {
                self.focus = rows.first().map(|row| row.id.clone());
            }
            return None;
        };
        let last = rows.len().saturating_sub(1);
        let to = match key {
            Key::Up => at.saturating_sub(1),
            Key::Down => at.saturating_add(1).min(last),
            Key::PageUp => at.saturating_sub(SHOWN),
            Key::PageDown => at.saturating_add(SHOWN).min(last),
            Key::Enter => return self.pick(rows),
        };
        self.focus = rows.get(to).map(|row| row.id.clone());
        None
    }

    /// The rows as drawn: the header, at most [`SHOWN`] rows with the
    /// focused one filled, and how many are not shown.
    pub fn lines(&self, rows: &[Row], around: Around<'_>, room: Room) -> Vec<Line> {
        let mut out: Vec<Line> = (around.header.iter())
            .map(|text| fit_line(Line::new(Tone::Dim, format!("  {text}")), room))
            .collect();
        let Some(at) = self.at(rows) else {
            return out;
        };
        let first = at.saturating_add(1).saturating_sub(SHOWN);
        let columns = Columns::of(rows, room);
        for (index, row) in rows.iter().enumerate().skip(first).take(SHOWN) {
            out.push(columns.line(row, index == at, room));
        }
        let hidden = rows.len().saturating_sub(SHOWN);
        if hidden > 0 {
            let text = format!("  … {hidden} more · {}", around.more);
            out.push(fit_line(Line::new(Tone::Dim, text), room));
        }
        out
    }
}

impl List {
    /// At most `shown` rows around the focused one, without a header, and
    /// how many are left out above and below them.
    pub(crate) fn around(
        &self,
        rows: &[Row],
        room: Room,
        shown: usize,
    ) -> (Vec<Line>, usize, usize) {
        let Some(at) = self.at(rows) else {
            return (Vec::new(), 0, 0);
        };
        let shown = shown.min(rows.len());
        let half = shown.saturating_sub(1).div_euclid(2);
        let first = at
            .saturating_sub(half)
            .min(rows.len().saturating_sub(shown));
        let columns = Columns::of(rows, room);
        let lines = (rows.iter().enumerate().skip(first).take(shown))
            .map(|(index, row)| columns.line(row, index == at, room));
        let below = rows.len().saturating_sub(first.saturating_add(shown));
        (lines.collect(), first, below)
    }
}

/// Whether rows are laid out for an ASCII terminal, which writes an arrow
/// as a word.
pub(crate) fn ascii(room: Room) -> bool {
    (room.measure)('↓') > 1
}

/// A path with no room keeps its end, the file's name; anything else is cut
/// at its end, with the row.
fn path_end(text: &str, width: usize, room: Room) -> String {
    // `…` is written as `~` in ASCII, which reads as the home folder.
    let dots = if ascii(room) { "..." } else { "…" };
    let path = text.contains('/') && !text.contains(char::is_whitespace);
    let mut kept = text;
    while path && cells(kept, room.measure).saturating_add(cells(dots, room.measure)) > width {
        let mut rest = kept.chars();
        if rest.next().is_none() || cells(text, room.measure) <= width {
            break;
        }
        kept = rest.as_str();
    }
    match kept.len() < text.len() {
        true => format!("{dots}{kept}"),
        false => text.to_owned(),
    }
}

/// The widths of the cells, over every row, so the columns do not move as
/// the list scrolls.
struct Columns {
    label: usize,
    middle: usize,
    /// Whether the right cell fits.
    right: bool,
}

impl Columns {
    fn of(rows: &[Row], room: Room) -> Self {
        let most = |cell: fn(&Row) -> &str| {
            let widths = rows.iter().map(|row| cells(cell(row), room.measure));
            widths.max().unwrap_or(0)
        };
        let (label, middle) = (most(|row| &row.label), most(|row| &row.middle));
        let right = most(|row| row.off.as_ref().unwrap_or(&row.right));
        // Two cells of focus lane, and two between the cells.
        let whole = [2, label, 2, middle, 2, right].iter().sum::<usize>();
        Columns {
            label,
            middle,
            right: right > 0 && whole <= room.width,
        }
    }

    fn line(&self, row: &Row, focused: bool, room: Room) -> Line {
        let pad = |text: &str, to: usize| {
            " ".repeat(
                to.saturating_sub(cells(text, room.measure))
                    .saturating_add(2),
            )
        };
        let off = row.off.is_some();
        let tone = |on: Tone| if off { Tone::Dim } else { on };
        let mut line = Line::new(Tone::Accent, if focused { "▸ " } else { "  " });
        if off {
            line.push(Tone::Dim, &row.label);
        } else if row.marks.is_empty() {
            let label_tone = if row.label.starts_with('/') {
                Tone::Accent
            } else {
                Tone::Plain
            };
            line.push(label_tone, &row.label);
        } else {
            marked(&mut line, &row.label, &row.marks);
        }
        let right = row.off.as_ref().unwrap_or(&row.right);
        // With no room for the right cell, a row that is off says why
        // where its middle would be.
        let middle = match &row.off {
            Some(why) if !self.right => why,
            _ => &row.middle,
        };
        let room_left = (room.width).saturating_sub(self.label.saturating_add(4));
        let middle = &path_end(middle, room_left, room);
        if !middle.is_empty() || (self.right && !right.is_empty()) {
            line.push(Tone::Plain, &pad(&row.label, self.label));
            line.push(tone(Tone::Dim), middle);
        }
        if self.right && !right.is_empty() {
            line.push(Tone::Plain, &pad(middle, self.middle));
            line.push(Tone::Dim, right);
        }
        let line = if focused {
            line.filled(Fill::Focus)
        } else {
            line
        };
        fit_line(line, room)
    }
}

/// Paint `label` with `marks` in [`Tone::Accent`] and the rest in
/// [`Tone::Plain`], matching `paths/files.rs`. Ranges must be in order and on
/// char boundaries; out-of-bounds or misaligned ranges are skipped safely.
fn marked(line: &mut Line, label: &str, marks: &[(usize, usize)]) {
    let mut done = 0;
    if label.starts_with('/') && marks.first().is_none_or(|&(from, _)| from >= 1) {
        line.push(Tone::Accent, "/");
        done = 1;
    }
    for &(from, to) in marks {
        if from < done
            || from > to
            || to > label.len()
            || !label.is_char_boundary(from)
            || !label.is_char_boundary(to)
        {
            continue;
        }
        line.push(Tone::Plain, label.get(done..from).unwrap_or_default());
        line.push(Tone::Accent, label.get(from..to).unwrap_or_default());
        done = to;
    }
    line.push(Tone::Plain, label.get(done..).unwrap_or_default());
}

#[cfg(test)]
mod tests;
