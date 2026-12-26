//! The calendar of use by day and its figures (#884).
//!
//! A column is a week, Monday first, the newest at the right. A day's level
//! is the quarter of the busiest day in view that it reached, and it is in
//! the cell's shape as well as its tone. A blank is a day before the record
//! began or one to come; a dot is a recorded day with no use.
use super::{
    date, ended,
    past::{Cells, Day, Past},
    session::short,
};
use crate::cells::{Room, cells};
use crate::line::{Line, Tone};

/// The cells before the first week: the weekday's name and a gap.
const LABEL: usize = 6;
/// The weeks of a year.
const YEAR: usize = 52;

/// The quarter of `busiest` that `tokens` reached, from 1; 0 for none.
pub(super) fn level(tokens: u64, busiest: u64) -> usize {
    if tokens == 0 {
        return 0;
    }
    let quarters = u128::from(tokens)
        .saturating_mul(4)
        .div_ceil(u128::from(busiest.max(1)));
    usize::try_from(quarters).unwrap_or(4).clamp(1, 4)
}

/// The most tokens a day of level `level` holds.
pub(super) fn bound(level: usize, busiest: u64) -> u64 {
    let level = u128::try_from(level).unwrap_or(u128::MAX);
    let part = u128::from(busiest).saturating_mul(level).div_euclid(4);
    u64::try_from(part).unwrap_or(u64::MAX)
}

/// The cell of a recorded day at `level`, in the way the terminal draws.
pub(super) fn cell(level: usize, how: Cells) -> (&'static str, Tone) {
    let at = level.saturating_sub(1).min(3);
    let of = |glyphs: [&'static str; 4]| glyphs.get(at).copied().unwrap_or("?");
    match (level, how) {
        (0, Cells::Digits) => ("-", Tone::Faint),
        (0, _) => ("·", Tone::Faint),
        (_, Cells::Tones) => {
            let tones = [Tone::Heat1, Tone::Heat2, Tone::Heat3, Tone::Amber];
            let tone = tones.get(at).copied().unwrap_or(Tone::Amber);
            (of(["▪", "▪", "■", "■"]), tone)
        }
        (_, Cells::Bars) => (of(["▁", "▃", "▅", "▇"]), Tone::Amber),
        (_, Cells::Digits) => (of(["1", "2", "3", "4"]), Tone::Plain),
    }
}

/// The days the grid shows.
struct Span {
    /// The Monday of the first column.
    from: i64,
    weeks: usize,
    /// The first day recorded.
    began: i64,
    today: i64,
}

impl Span {
    /// As many weeks as fit in `width` cells, 52 at most, and no more than
    /// the record has.
    fn fitted(past: &Past, began: i64, width: usize) -> Self {
        let fit = (width.saturating_sub(LABEL).div_euclid(2)).clamp(1, YEAR);
        let now = date::monday(past.today);
        // Before 0 only for a record begun after today, and then `recorded`
        // is at most 1 and made 1 below, however the division rounds.
        let recorded = (now.saturating_sub(date::monday(began)).div_euclid(7)).saturating_add(1);
        let weeks = usize::try_from(recorded.max(1)).unwrap_or(1).min(fit);
        let back = i64::try_from(weeks.saturating_sub(1)).unwrap_or(0);
        Span {
            from: now.saturating_sub(back.saturating_mul(7)),
            weeks,
            began,
            today: past.today,
        }
    }

    /// The day in column `week`, row `weekday`.
    fn day(&self, week: usize, weekday: i64) -> i64 {
        let week = i64::try_from(week).unwrap_or(0);
        // At most 52 weeks: nothing here saturates.
        self.from
            .saturating_add(week.saturating_mul(7).saturating_add(weekday))
    }

    /// Whether the record knows of `day`.
    fn knows(&self, day: i64) -> bool {
        day >= self.began.max(self.from) && day <= self.today
    }

    fn known<'a>(&'a self, past: &'a Past) -> impl Iterator<Item = (i64, Day)> + 'a {
        (past.days.iter())
            .filter(|(day, _)| self.knows(**day))
            .map(|(day, held)| (*day, *held))
    }
}

/// A month is named over its first whole week. Where none starts in view the
/// first column says its month.
fn months(span: &Span, width: usize) -> Line {
    let mut text = String::new();
    for week in 0..span.weeks {
        let monday = span.day(week, 0);
        let at = LABEL.saturating_add(week.saturating_mul(2));
        // A month whose name has no room is not named.
        if date::civil(monday).2 <= 7 && at.saturating_add(3) <= width {
            text.push_str(&" ".repeat(at.saturating_sub(text.len())));
            text.push_str(date::month(monday));
        }
    }
    if text.is_empty() {
        text = format!("{}{}", " ".repeat(LABEL), date::month(span.today));
    }
    Line::new(Tone::Dim, text)
}

fn grid(out: &mut Vec<Line>, past: &Past, span: &Span, (busiest, how): (u64, Cells)) {
    const NAMES: [&str; 7] = ["Mon", "", "Wed", "", "Fri", "", "Sun"];
    for (weekday, name) in (0..).zip(NAMES) {
        let mut line = Line::new(Tone::Dim, format!("{name:<LABEL$}"));
        for week in 0..span.weeks {
            let day = span.day(week, weekday);
            let (glyph, tone) = if span.knows(day) {
                let tokens = past.days.get(&day).map_or(0, |held| held.tokens);
                cell(level(tokens, busiest), how)
            } else {
                (" ", Tone::Plain)
            };
            line.push(tone, glyph);
            line.push(Tone::Plain, " ");
        }
        line.truncate(line.text.trim_end().len());
        out.push(line);
    }
}

/// What each level holds, with the bounds the cells were drawn with, and
/// when the record began; wrapped between its items.
fn legend(out: &mut Vec<Line>, span: &Span, (busiest, how): (u64, Cells), room: Room) {
    let item = |level: usize, said: String| {
        let (glyph, tone) = cell(level, how);
        (glyph, tone, said)
    };
    let mut items = vec![item(0, "none".to_owned())];
    // With nothing used there is no bound to say.
    let levels = if busiest == 0 { 0 } else { 4 };
    items.extend((1..=levels).map(|at| item(at, format!("to {}", short(bound(at, busiest))))));
    let mut line = Line::new(Tone::Plain, "");
    for (glyph, tone, said) in items {
        // The cells of a short line: no sum below saturates.
        let need = (cells(glyph, room.measure).saturating_add(cells(&said, room.measure)))
            .saturating_add(1);
        let taken = cells(&line.text, room.measure).saturating_add(need);
        if !line.text.is_empty() && taken.saturating_add(2) > room.width {
            out.push(std::mem::replace(&mut line, Line::new(Tone::Plain, "")));
        }
        if !line.text.is_empty() {
            line.push(Tone::Plain, "  ");
        }
        line.push(tone, glyph);
        line.push(Tone::Plain, " ");
        line.push(Tone::Dim, &said);
    }
    let began = if span.began == span.today {
        "the record began today".to_owned()
    } else {
        format!("the record began {}", date::long(span.began))
    };
    let used = cells(&line.text, room.measure);
    if (used.saturating_add(cells(&began, room.measure))).saturating_add(4) <= room.width {
        out.push(ended(line, &[began], room));
    } else {
        out.push(line);
        out.push(Line::new(Tone::Dim, began));
    }
}

/// `7,410`.
pub(super) fn grouped(count: u64) -> String {
    let digits = count.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        // `at` is below the length.
        if at > 0 && digits.len().saturating_sub(at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Four counts over the span, each over its label: abreast, or two by two.
fn figures(out: &mut Vec<Line>, past: &Past, span: &Span, room: Room) {
    let sum = |of: fn(&Day) -> u64| {
        (span.known(past)).fold(0_u64, |sum, (_, day)| sum.saturating_add(of(&day)))
    };
    let busiest = span
        .known(past)
        .max_by_key(|(day, held)| (held.tokens, *day));
    let used = span
        .known(past)
        .filter(|(_, held)| held.requests > 0)
        .count();
    let since = span.today.saturating_sub(span.began.max(span.from));
    let recorded = since.saturating_add(1).max(1);
    let (most, when) = match busiest.filter(|(_, held)| held.tokens > 0) {
        Some((day, held)) => (short(held.tokens), format!(", {}", date::short(day))),
        None => ("none".to_owned(), String::new()),
    };
    let four = [
        (short(sum(|day| day.tokens)), "tokens".to_owned()),
        (grouped(sum(|day| day.requests)), "requests".to_owned()),
        (format!("{used} of {recorded}"), "days with use".to_owned()),
        (most, format!("busiest day{when}")),
    ];
    // Four abreast, else two by two, else one under another: a number and
    // its label are never cut.
    let widest = (four.iter())
        .flat_map(|(number, label)| [cells(number, room.measure), cells(label, room.measure)])
        .max()
        .unwrap_or(0);
    let abreast = [4, 2]
        .into_iter()
        .find(|n| room.width.div_euclid(*n) > widest)
        .unwrap_or(1);
    // `abreast` is 1, 2 or 4.
    let column = room.width.div_euclid(abreast);
    for (at, row) in four.chunks(abreast).enumerate() {
        if at > 0 {
            out.push(Line::new(Tone::Plain, ""));
        }
        let mut numbers = Line::new(Tone::Plain, "");
        let mut labels = Line::new(Tone::Plain, "");
        for (at, (number, label)) in row.iter().enumerate() {
            let start = at.saturating_mul(column);
            numbers.push(
                Tone::Plain,
                &" ".repeat(start.saturating_sub(cells(&numbers.text, room.measure))),
            );
            numbers.push(Tone::Strong, number);
            labels.push(
                Tone::Plain,
                &" ".repeat(start.saturating_sub(cells(&labels.text, room.measure))),
            );
            labels.push(Tone::Dim, label);
        }
        out.extend([numbers, labels]);
    }
}

/// What the heading says the grid spans, longest first.
pub(super) fn spanned(past: &Past, width: usize) -> Vec<String> {
    let Some(began) = past.first else {
        return Vec::new();
    };
    let span = Span::fitted(past, began, width);
    let to = date::long(past.today);
    let weeks = match span.weeks {
        _ if began == past.today => "since today".to_owned(),
        1 => "1 week to".to_owned(),
        weeks => format!("{weeks} weeks to"),
    };
    let first = if began == past.today {
        format!("{weeks}, {to}")
    } else {
        format!("{weeks} {to}")
    };
    vec![
        format!("{first} · tokens the provider reported, by day"),
        format!("{first} · tokens by day"),
        first,
    ]
}

/// The month row, the seven rows of days, the legend and the figures, in a
/// block `room.width` cells wide.
pub(super) fn calendar(past: &Past, began: i64, how: Cells, room: Room) -> Vec<Line> {
    let span = Span::fitted(past, began, room.width);
    let busiest = (span.known(past).map(|(_, day)| day.tokens))
        .max()
        .unwrap_or(0);
    let mut out = vec![months(&span, room.width)];
    grid(&mut out, past, &span, (busiest, how));
    out.push(Line::new(Tone::Plain, ""));
    legend(&mut out, &span, (busiest, how), room);
    out.push(Line::new(Tone::Plain, ""));
    figures(&mut out, past, &span, room);
    out
}
