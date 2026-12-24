//! The rows of each thing on the `/login` screen.
use super::{
    Fill, Item, Join, Line, MARGIN, Page, Provider, Room, State, Tone, cells, layout, plain,
};

/// Below this width whose sign-in it is moves to the second row, and below
/// the next the kind of sign-in too.
const WHOSE: usize = 90;
const KIND: usize = 70;
/// The cells of a meter, on a wide screen and a narrow one.
const METER: usize = 24;
const SHORT_METER: usize = 14;

fn spaces(count: usize) -> String {
    " ".repeat(count)
}

/// `text` and blanks up to `width` cells.
fn padded(text: &str, width: usize, room: Room) -> String {
    format!("{text}{}", spaces(width.saturating_sub(cells(text, room))))
}

/// The widest of `words` and three cells after it.
fn column<'a>(words: impl Iterator<Item = &'a str>, room: Room) -> usize {
    words
        .map(|word| cells(word, room))
        .max()
        .unwrap_or(0)
        .saturating_add(3)
}

pub(super) fn rows(page: &Page, focus: usize, room: Room) -> Vec<(Line, Option<usize>)> {
    let names = page.items.iter().filter_map(|item| match item {
        Item::Provider(one) => Some(one.name.as_str()),
        Item::Gap
        | Item::Text(..)
        | Item::Link(_)
        | Item::Masked { .. }
        | Item::Choice { .. }
        | Item::Models(..)
        | Item::Window { .. } => None,
    });
    let labels = page.items.iter().filter_map(|item| match item {
        Item::Choice { label, .. } => Some(label.as_str()),
        Item::Gap
        | Item::Text(..)
        | Item::Link(_)
        | Item::Masked { .. }
        | Item::Provider(_)
        | Item::Models(..)
        | Item::Window { .. } => None,
    });
    let facts = page.items.iter().filter_map(|item| match item {
        Item::Window { label, .. } => Some(label.as_str()),
        Item::Models(..) => Some("models"),
        Item::Gap
        | Item::Text(..)
        | Item::Link(_)
        | Item::Masked { .. }
        | Item::Choice { .. }
        | Item::Provider(_) => None,
    });
    let widths = (
        column(names, room).max(13),
        column(labels, room),
        column(facts, room),
    );
    let mut out = vec![plain(Line::new(Tone::Plain, ""))];
    let mut choice = 0_usize;
    for item in &page.items {
        let here = item.chooses().then_some(choice);
        let focused = here == Some(focus);
        match item {
            Item::Gap => out.push(plain(Line::new(Tone::Plain, ""))),
            Item::Text(tone, words) => out.extend(text(*tone, words, room).map(plain)),
            Item::Link(address) => out.extend(link(address, room).map(plain)),
            Item::Masked { label, typed } => out.push(plain(masked(label, *typed, room))),
            Item::Choice { label, note } => {
                let row = numbered((choice, focused), (label, note), widths.1, room);
                out.push((focus_on(row, focused), here));
            }
            Item::Provider(one) => {
                for row in provider(one, focused, widths.0, room) {
                    out.push((focus_on(row, focused), here));
                }
            }
            Item::Models(first, all) => out.push(plain(models(first, *all, widths.2, room))),
            Item::Window {
                label,
                left,
                resets,
            } => out.push(plain(window(
                &padded(label, widths.2, room),
                *left,
                resets.as_deref(),
                room,
            ))),
        }
        if item.chooses() {
            choice = choice.saturating_add(1);
        }
    }
    out
}

fn focus_on(line: Line, focused: bool) -> Line {
    if focused {
        line.filled(Fill::Focus)
    } else {
        line
    }
}

fn marker(focused: bool) -> Line {
    let mut line = Line::new(Tone::Plain, spaces(MARGIN));
    line.push(Tone::Accent, if focused { "❯ " } else { "  " });
    line
}

fn text(tone: Tone, words: &str, room: Room) -> impl Iterator<Item = Line> {
    let width = room.width.saturating_sub(MARGIN);
    let rows = layout::wrap(words, width, room.measure);
    rows.into_iter().enumerate().map(move |(at, row)| {
        let mut line = Line::new(Tone::Plain, spaces(MARGIN));
        line.push(tone, &row);
        line.laid(MARGIN, if at == 0 { Join::Break } else { Join::Space })
    })
}

/// The address over as many rows as it takes: a copy of them is it, whole.
fn link(address: &str, room: Room) -> impl Iterator<Item = Line> {
    let width = room.width.saturating_sub(MARGIN).max(1);
    let mut rows = vec![String::new()];
    let mut used = 0_usize;
    for letter in address.chars() {
        let wide = (room.measure)(letter);
        if used.saturating_add(wide) > width && used > 0 {
            rows.push(String::new());
            used = 0;
        }
        if let Some(row) = rows.last_mut() {
            row.push(letter);
        }
        used = used.saturating_add(wide);
    }
    rows.into_iter().enumerate().map(|(at, row)| {
        let mut line = Line::new(Tone::Plain, spaces(MARGIN));
        line.push(Tone::Host, &row);
        line.laid(MARGIN, if at == 0 { Join::Break } else { Join::Cut })
    })
}

/// Dots for what is typed: never a character of it.
fn masked(label: &str, typed: usize, room: Room) -> Line {
    let mut line = Line::new(Tone::Plain, format!("{}{label}  ", spaces(MARGIN)));
    let counted = match typed {
        0 => String::new(),
        1 => "  1 character".to_owned(),
        many => format!("  {many} characters"),
    };
    let taken = cells(&line.text, room)
        .saturating_add(cells(&counted, room))
        .saturating_add(1);
    let fit = (room.width.saturating_sub(taken))
        .checked_div((room.measure)('•').max(1))
        .unwrap_or(0);
    line.push(Tone::Plain, &"•".repeat(typed.min(fit)));
    line.push(Tone::Accent, "█");
    line.push(Tone::Dim, &counted);
    line
}

fn numbered(
    (at, focused): (usize, bool),
    (label, note): (&str, &str),
    column: usize,
    room: Room,
) -> Line {
    let mut line = marker(focused);
    line.push(Tone::Dim, &format!("{}  ", at.saturating_add(1)));
    line.push(Tone::Strong, label);
    let gap = column.saturating_sub(cells(label, room));
    let whole = cells(&line.text, room)
        .saturating_add(gap)
        .saturating_add(cells(note, room));
    if !note.is_empty() && whole <= room.width {
        line.push(Tone::Plain, &spaces(gap));
        line.push(Tone::Dim, note);
    }
    line
}

fn state(state: State) -> (Tone, &'static str, Tone, &'static str) {
    match state {
        State::SignedIn => (Tone::Good, "●", Tone::Good, "signed in"),
        State::Environment => (Tone::Good, "●", Tone::Good, "environment key"),
        State::NotSignedIn => (Tone::Faint, "○", Tone::Dim, "not signed in"),
        State::Ended => (Tone::Warn, "!", Tone::Warn, "sign-in ended"),
        State::Refused => (Tone::Bad, "✗", Tone::Bad, "key refused"),
    }
}

fn provider(one: &Provider, focused: bool, name: usize, room: Room) -> [Line; 2] {
    let mut top = marker(focused);
    top.push(Tone::Strong, &padded(&one.name, name, room));
    let (mark_tone, mark, tone, words) = state(one.state);
    top.push(mark_tone, mark);
    top.push(tone, &format!(" {}", padded(words, 16, room)));
    let mut under: Vec<&str> = Vec::new();
    if room.width >= KIND {
        top.push(Tone::Dim, &padded(&one.kind, 14, room));
    } else {
        under.push(&one.kind);
    }
    if room.width >= WHOSE {
        top.push(Tone::Dim, &one.whose);
    } else {
        under.push(&one.whose);
    }
    if let Some((window, left)) = &one.left {
        let said = format!("{window} {left}% left");
        let taken = cells(&top.text, room)
            .saturating_add(cells(&said, room))
            .saturating_add(MARGIN);
        if taken < room.width {
            // `taken` is below the width here: nothing saturates.
            top.push(Tone::Plain, &spaces(room.width.saturating_sub(taken)));
            top.push(Tone::Dim, &format!("{window} "));
            top.push(share_tone(*left), &format!("{left}% left"));
        }
    }
    under.extend(one.detail.iter().map(String::as_str));
    under.retain(|part| !part.is_empty());
    let indent = MARGIN.saturating_mul(2);
    let width = room.width.saturating_sub(indent);
    let mut said = String::new();
    for part in under {
        let next = match said.is_empty() {
            true => part.to_owned(),
            false => format!("{said} · {part}"),
        };
        // What does not fit is dropped from the end.
        if !said.is_empty() && cells(&next, room) > width {
            break;
        }
        said = next;
    }
    let mut second = Line::new(Tone::Plain, spaces(indent));
    second.push(Tone::Dim, &said);
    [top, second]
}

fn share_tone(left: u8) -> Tone {
    match left {
        0 => Tone::Bad,
        1..=20 => Tone::Warn,
        _ => Tone::Strong,
    }
}

fn models(first: &[String], all: usize, label: usize, room: Room) -> Line {
    let mut line = Line::new(Tone::Plain, spaces(MARGIN));
    line.push(Tone::Dim, &padded("models", label, room));
    let width = room.width.saturating_sub(cells(&line.text, room));
    let said = (0..=first.len())
        .rev()
        .map(|shown| {
            let mut parts: Vec<String> = first.iter().take(shown).cloned().collect();
            let more = all.saturating_sub(shown);
            if more > 0 {
                parts.push(format!("{more} more"));
            }
            parts.join(" · ")
        })
        .find(|said| cells(said, room) <= width)
        .unwrap_or_else(|| format!("{all} models"));
    line.push(Tone::Plain, &said);
    line
}

/// A meter of a limit shows what is left, and empties.
fn window(label: &str, left: u8, resets: Option<&str>, room: Room) -> Line {
    let mut line = Line::new(Tone::Plain, spaces(MARGIN));
    line.push(Tone::Dim, label);
    let share = format!("{left}% left");
    line.push(share_tone(left), &padded(&share, 11, room));
    let size = if room.width >= KIND {
        METER
    } else {
        SHORT_METER
    };
    let full = usize::from(left.min(100))
        .saturating_mul(size)
        .checked_div(100)
        .unwrap_or(0);
    line.push(Tone::Amber, &"▰".repeat(full));
    line.push(Tone::Faint, &"▱".repeat(size.saturating_sub(full)));
    if let Some(at) = resets {
        let said = format!("  resets {at}");
        if cells(&line.text, room).saturating_add(cells(&said, room)) <= room.width {
            line.push(Tone::Dim, &said);
        }
    }
    line
}
