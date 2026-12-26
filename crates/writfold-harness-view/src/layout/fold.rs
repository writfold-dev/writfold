//! A call's head (#1310). In the transcript it is its first line, on two
//! rows at most, and one row says how many lines follow. In the pager it is
//! the whole command, a row to a line, as the box draws it.
use super::head;
use crate::cells::{Room, cells, fit_line};
use crate::{
    decide::command_lines,
    line::{Join, Line, Tone},
};

/// How a head is drawn, by where it is read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Form {
    /// The transcript: folded, and `Ctrl+O` shows the rest.
    Folded,
    /// An opened agent's screen: folded. No key shows the rest from there.
    Opened,
    /// The pager: all of it.
    Whole,
}

/// The rows a folded head's first line may take.
const HEAD_ROWS: usize = 2;

/// The head `Tool(subject)` of a call, in `form`.
pub(crate) fn call_head(
    out: &mut Vec<Line>,
    glyph: (&str, Tone),
    text: &str,
    room: Room,
    form: Form,
) {
    match form {
        Form::Whole => whole(out, glyph, text, room),
        Form::Folded => folded(out, glyph, text, room, " \u{b7} Ctrl+O"),
        Form::Opened => folded(out, glyph, text, room, ""),
    }
}

/// A head as one line, for where there is one row to say it in: the status
/// of an agent, a list of calls.
pub(crate) fn one_line(head: &str) -> String {
    match head.split_once('\n') {
        Some((first, _)) => format!("{first} \u{2026})"),
        None => head.to_owned(),
    }
}

fn folded(out: &mut Vec<Line>, glyph: (&str, Tone), text: &str, room: Room, key: &str) {
    let (shown, more) = match text.split_once('\n') {
        Some((first, rest)) => (format!("{first})"), rest.split('\n').count()),
        None => (text.to_owned(), 0),
    };
    let start = out.len();
    head(out, glyph, &shown, room);
    if out.len().saturating_sub(start) > HEAD_ROWS {
        out.truncate(start.saturating_add(HEAD_ROWS));
        if let Some(last) = out.last_mut() {
            cut(last, room);
        }
    }
    if more > 0 {
        let s = if more == 1 { "" } else { "s" };
        let count = format!("\u{2026} {more} more line{s}{key}");
        let row = Line::parts(&[(Tone::Faint, "  "), (Tone::Dim, &count)]).laid(2, Join::Added);
        out.push(fit_line(row, room));
    }
}

/// End a row with `…`, within the width.
fn cut(line: &mut Line, room: Room) {
    let mark = (room.measure)('\u{2026}');
    let mut used: usize = cells(&line.text, room.measure);
    let mut end = line.text.len();
    for (at, letter) in line.text.char_indices().rev() {
        if used.saturating_add(mark) <= room.width {
            break;
        }
        used = used.saturating_sub((room.measure)(letter));
        end = at;
    }
    line.truncate(end);
    line.push(Tone::Faint, "\u{2026}");
}

/// Every line of the command on a row of its own, `┆` before a row that
/// only goes on from the one above.
fn whole(out: &mut Vec<Line>, glyph: (&str, Tone), text: &str, room: Room) {
    let gutter: usize = cells(glyph.0, room.measure);
    let width = room.width.saturating_sub(gutter);
    let rows = command_lines(text, width, room.measure);
    let name = text.find('(').unwrap_or_default();
    // A head that fits one row is drawn as it is everywhere.
    if rows.len() < 2 {
        head(out, glyph, text, room);
        return;
    }
    for (at, row) in rows.into_iter().enumerate() {
        let (lead, tone, joins) = match () {
            () if at == 0 => (glyph.0, glyph.1, Join::Break),
            () if row.wrapped => ("\u{2506} ", Tone::Faint, Join::Cut),
            () => ("  ", Tone::Faint, Join::Break),
        };
        let strong = if at == 0 { name.min(row.text.len()) } else { 0 };
        let (tool, rest) = row.text.split_at_checked(strong).unwrap_or(("", &row.text));
        let line = Line::parts(&[(tone, lead), (Tone::Strong, tool), (Tone::Plain, rest)]);
        out.push(line.laid(lead.len(), joins));
    }
}
