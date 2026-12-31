//! A limit's window as it is drawn (#1115): what is left of it, said as
//! `38% left` beside a meter that empties, and when it starts again. A part
//! that was not stated is not drawn.
use super::{date, models::padded};
use crate::cells::{Room, cells, joined};
use crate::line::{Line, Tone};
use writfold_harness::event::{Resets, Window};

/// The cells a row is indented under its provider.
const INDENT: usize = 2;
/// The column of the labels, at least.
const LABEL: usize = 10;
/// From this share left a window is nearly used.
const LOW: u64 = 20;

/// The share left of a window, as a fraction.
fn fraction(window: &Window) -> Option<(u64, u64)> {
    match (window.used, window.left) {
        (Some(used), _) => Some((10_000_u64.saturating_sub(u64::from(used)), 10_000)),
        (None, Some((left, of))) if of > 0 => Some((left, of)),
        _ => None,
    }
}

/// A fraction in whole percents: `0%` and `100%` only of none and of all.
pub(super) fn percents(part: u64, of: u64) -> u64 {
    let (part, of) = (u128::from(part), u128::from(of.max(1)));
    // A u64 by 100 and half of another fit in a u128, and `of` is not 0.
    let scaled = part.saturating_mul(100).saturating_add(of.div_euclid(2));
    let rounded = scaled.checked_div(of).unwrap_or(0);
    let rounded = u64::try_from(rounded).unwrap_or(100);
    match () {
        () if part == 0 => 0,
        () if part >= of => 100,
        () => rounded.clamp(1, 99),
    }
}

/// The filled cells of a meter of `width`: none only of nothing, all only
/// of all.
fn filled(part: u64, of: u64, width: usize) -> usize {
    let (part, of) = (u128::from(part), u128::from(of.max(1)));
    // A u64 by a meter's few cells fits in a u128, and `of` is not 0.
    let cells = u128::try_from(width).unwrap_or(u128::MAX);
    let scaled = part.saturating_mul(cells).saturating_add(of.div_euclid(2));
    let rounded = scaled.checked_div(of).unwrap_or(0);
    let rounded = usize::try_from(rounded).unwrap_or(width);
    match () {
        () if part == 0 => 0,
        () if part >= of => width,
        () => rounded.clamp(1, width.saturating_sub(1).max(1)),
    }
}

/// The day and the time of day of `at`, `zone` seconds east of UTC.
fn local(at: u64, zone: i64) -> (i64, String) {
    let local = i64::try_from(at).unwrap_or(i64::MAX).saturating_add(zone);
    let seconds = local.rem_euclid(86_400);
    // `seconds` is in 0..86_400.
    let (hour, minute) = (
        seconds.div_euclid(3_600),
        seconds.div_euclid(60).rem_euclid(60),
    );
    (local.div_euclid(86_400), format!("{hour:02}:{minute:02}"))
}

/// The name of a day counted from 1 January 1970, a Thursday.
fn weekday(day: i64) -> &'static str {
    const NAMES: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let at = usize::try_from(day.saturating_add(4).rem_euclid(7)).unwrap_or(0);
    NAMES.get(at).copied().unwrap_or("")
}

/// `14:02` today, else `21 Dec 22:10`.
pub(super) fn stamp(at: u64, now: u64, zone: i64) -> String {
    let (day, time) = local(at, zone);
    match local(now, zone).0 == day {
        true => time,
        false => format!("{} {time}", date::short(day)),
    }
}

/// When a saved reset expires (#1146): the time too within a week, as a
/// window's reset is written, else the day alone.
pub(super) fn expiry(at: u64, now: u64, zone: i64) -> String {
    let (day, _) = local(at, zone);
    match day.saturating_sub(local(now, zone).0) {
        0..7 => moment(at, now, zone),
        _ => date::short(day),
    }
}

/// When a window starts again: `today 17:40`, `Sat 26 Dec 14:00` within a
/// week, else `8 Jan 06:00`.
fn moment(at: u64, now: u64, zone: i64) -> String {
    let (day, time) = local(at, zone);
    let away = day.saturating_sub(local(now, zone).0);
    match away {
        0 => format!("today {time}"),
        1..7 => format!("{} {} {time}", weekday(day), date::short(day)),
        _ => format!("{} {time}", date::short(day)),
    }
}

/// `weekly` for 10,080 minutes and only for them, `monthly` for 28 to 31
/// days, else the length; with no length, the provider's name.
pub(super) fn label(window: &Window) -> String {
    let Some(length) = window.length else {
        return crate::decide::escape(&window.name);
    };
    match length {
        604_800 => return "weekly".to_owned(),
        2_419_200..=2_678_400 if length.is_multiple_of(86_400) => return "monthly".to_owned(),
        _ => {}
    }
    let (count, unit) = [(86_400, "day"), (3_600, "hour"), (60, "minute")]
        .into_iter()
        .find(|(size, _)| length >= *size && length.is_multiple_of(*size))
        .map_or((length, "second"), |(size, unit)| {
            (length.div_euclid(size), unit)
        });
    let s = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{s}")
}

/// `9,412`, `840k`, `2M`: grouped in full below a hundred thousand.
fn amount(count: u64) -> String {
    let short = |size: u64, unit: &str| {
        // `size` is a thousand or more, so neither divisor is 0.
        let tenths = count.checked_div(size.div_euclid(10)).unwrap_or(0);
        match tenths.rem_euclid(10) {
            0 => format!("{}{unit}", tenths.div_euclid(10)),
            part => format!("{}.{part}{unit}", tenths.div_euclid(10)),
        }
    };
    match count {
        1_000_000_000.. => short(1_000_000_000, "B"),
        1_000_000.. => short(1_000_000, "M"),
        100_000.. => format!("{}k", count.div_euclid(1_000)),
        1_000.. => format!("{},{:03}", count.div_euclid(1_000), count.rem_euclid(1_000)),
        _ => count.to_string(),
    }
}

/// When the window starts again, in seconds since 1970, if that was said.
fn ends(window: &Window, at: u64) -> Option<u64> {
    match window.resets.as_ref()? {
        Resets::At(time) => Some(*time),
        Resets::After(seconds, _) => Some(at.saturating_add(*seconds)),
    }
}

/// Where the reader is in time.
#[derive(Clone, Copy)]
pub(super) struct Clock {
    pub now: u64,
    pub zone: i64,
}

/// One window as the columns say it.
pub(super) struct Row {
    label: String,
    share: Option<(u64, u64)>,
    of: Option<String>,
    reset: Option<String>,
    /// Said instead of all the rest.
    over: Option<String>,
}

impl Row {
    /// `window` as stated at `at`, under `name` when it is not the main
    /// limit's.
    pub(super) fn of(window: &Window, name: Option<&str>, at: u64, clock: Clock) -> Self {
        let ended = ends(window, at).filter(|end| *end <= clock.now);
        let over = ended.map(|end| {
            let (stated, ended) = (
                stamp(at, clock.now, clock.zone),
                stamp(end, clock.now, clock.zone),
            );
            format!("stated {stated} · that window ended {ended}")
        });
        let label = match name {
            Some(name) => format!("{} {}", crate::decide::escape(name), label(window)),
            None => label(window),
        };
        Row {
            label,
            share: fraction(window),
            of: (window.left).map(|(left, of)| format!("{} of {}", amount(left), amount(of))),
            reset: window.resets.as_ref().map(|resets| match resets {
                Resets::At(time) => moment(*time, clock.now, clock.zone),
                Resets::After(_, said) => format!("{} later", crate::decide::escape(said)),
            }),
            over,
        }
    }

    /// Whether nothing is left of it, by a statement that still stands.
    pub(super) fn used_up(&self) -> bool {
        self.over.is_none() && self.share.is_some_and(|(part, _)| part == 0)
    }
}

/// The column of the labels of `rows`.
pub(super) fn column(rows: &[Row], room: Room) -> usize {
    let widest = rows.iter().map(|row| cells(&row.label, room.measure)).max();
    LABEL.max(widest.unwrap_or(0).saturating_add(2))
}

/// The label of a row, indented, in its column.
pub(super) fn named(label: &str, column: usize, room: Room) -> Line {
    let mut line = Line::new(Tone::Plain, " ".repeat(INDENT));
    line.push(Tone::Dim, &padded(label, column, room));
    line
}

/// What a row holds besides its label and share.
#[derive(Clone, Copy)]
struct Shape {
    meter: usize,
    /// The word `resets` before the time.
    word: bool,
    of: bool,
}

fn line(row: &Row, shape: Shape, column: usize, room: Room) -> Line {
    let mut line = named(&row.label, column, room);
    if let Some((part, of)) = row.share {
        let percent = percents(part, of);
        let (share, meter) = match percent {
            0..=5 => (Tone::Bad, Tone::Bad),
            percent if percent <= LOW => (Tone::Warn, Tone::Warn),
            _ => (Tone::Strong, Tone::Amber),
        };
        let text = format!("{percent}% left");
        let blank = 9_usize.saturating_sub(cells(&text, room.measure));
        line.push(share, &text);
        line.push(Tone::Plain, &" ".repeat(blank.saturating_add(1)));
        if shape.meter > 0 {
            let full = filled(part, of, shape.meter);
            line.push(meter, &"▪".repeat(full));
            line.push(Tone::Faint, &"▫".repeat(shape.meter.saturating_sub(full)));
            line.push(Tone::Plain, "  ");
        }
    }
    if let Some(of) = row.of.as_deref().filter(|_| shape.of) {
        line.push(Tone::Dim, &format!("{of}  "));
    }
    if let Some(reset) = &row.reset {
        let tone = if row.used_up() { Tone::Bad } else { Tone::Dim };
        let word = if shape.word { "resets " } else { "" };
        line.push(tone, &format!("{word}{reset}"));
    }
    line.truncate(line.text.trim_end().len());
    line
}

pub(super) fn dim(out: &mut Vec<Line>, indent: usize, tone: Tone, text: &str, room: Room) {
    let width = room.width.saturating_sub(indent);
    for (joins, part) in joined(text, width, room.measure) {
        let mut line = Line::new(Tone::Plain, " ".repeat(indent));
        line.push(tone, &part);
        out.push(line.laid(indent, joins));
    }
}

/// The rows, in one line each as wide as the room allows: the meter's cells
/// follow the screen; `of`, the word `resets` and then the meter give way,
/// and the reset goes under the share. A share and a time are never cut.
pub(super) fn table(out: &mut Vec<Line>, rows: &[Row], screen: usize, room: Room) {
    let column = column(rows, room);
    let meter = match screen {
        96.. => 34,
        80.. => 20,
        _ => 14,
    };
    let all = Shape {
        meter,
        word: screen >= 80,
        of: true,
    };
    let less = Shape { of: false, ..all };
    let bare = Shape {
        word: false,
        ..less
    };
    let small = Shape { meter: 8, ..bare };
    let none = Shape { meter: 0, ..bare };
    let fits = |shape: &Shape| {
        (rows.iter().filter(|row| row.over.is_none()))
            .all(|row| cells(&line(row, *shape, column, room).text, room.measure) <= room.width)
    };
    let shape = [all, less, bare, small, none].into_iter().find(fits);
    for row in rows {
        match (&row.over, shape) {
            (Some(text), _) => {
                let mut line = named(&row.label, column, room);
                if cells(&line.text, room.measure).saturating_add(cells(text, room.measure))
                    <= room.width
                {
                    line.push(Tone::Dim, text);
                    out.push(line);
                } else {
                    line.truncate(line.text.trim_end().len());
                    out.push(line);
                    dim(out, INDENT.saturating_mul(2), Tone::Dim, text, room);
                }
            }
            (None, Some(shape)) => out.push(line(row, shape, column, room)),
            (None, None) => {
                let above = Row {
                    label: row.label.clone(),
                    share: row.share,
                    of: None,
                    reset: None,
                    over: None,
                };
                out.push(line(&above, none, column, room));
                if let Some(reset) = &row.reset {
                    dim(out, INDENT.saturating_mul(2), Tone::Dim, reset, room);
                }
            }
        }
    }
}

/// How much the status line's field asks to be seen.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mood {
    Fine,
    Low,
    Out,
}

/// The status line's share of a limit (#1115), its parts apart so that the
/// line can place them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Standing {
    pub label: String,
    pub left: u8,
    /// Where nothing is left: when it starts again, `Sat 14:00`, or the day
    /// alone a week or more away.
    pub reset: Option<String>,
    pub mood: Mood,
}

/// What is left of the longest window stated at `at` that has not ended. A
/// shorter one with less than 20% left takes its place: it ends the work
/// first. With no stated length, the one with the least left.
pub fn standing(windows: &[Window], at: u64, now: u64, zone: i64) -> Option<Standing> {
    let open: Vec<(&Window, u64)> = (windows.iter())
        .filter(|window| ends(window, at).is_none_or(|end| end > now))
        .filter_map(|window| {
            let (part, of) = fraction(window)?;
            Some((window, percents(part, of)))
        })
        .collect();
    let longest = (open.iter().copied())
        .max_by(|(a, left), (b, other)| a.length.cmp(&b.length).then(other.cmp(left)))?;
    let short = (open.iter().copied())
        .filter(|(window, left)| window.length < longest.0.length && *left < LOW)
        .min_by_key(|(_, left)| *left);
    let (window, left) = match short {
        Some(short) if longest.1 > 0 => short,
        _ => longest,
    };
    let mood = match left {
        0 => Mood::Out,
        left if left <= LOW => Mood::Low,
        _ => Mood::Fine,
    };
    let reset = (ends(window, at).filter(|_| mood == Mood::Out)).map(|end| {
        let (day, time) = local(end, zone);
        // A weekday names one day only within a week.
        match day.saturating_sub(local(now, zone).0) {
            ..7 => format!("{} {time}", weekday(day)),
            _ => date::short(day),
        }
    });
    Some(Standing {
        label: label(window),
        left: u8::try_from(left).unwrap_or(100),
        reset,
        mood,
    })
}
