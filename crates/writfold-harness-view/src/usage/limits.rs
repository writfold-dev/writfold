//! The Limits section of the Overview (#881): a row for each window a
//! response stated. A part that was not stated is not drawn, and nothing is
//! worked out from one number.
//!
//! Narrow: the meter has twelve cells, then `used` goes, then what is left
//! of what. A share and a reset time are never cut.
use super::{About, MARGIN, PLAN, SignIn, WIDE, cells, date, ended, models::padded, spaces};
use crate::{
    layout::{self, Room},
    line::{Line, Tone},
    scene::Scene,
};
use writfold_harness::event::{Resets, Stated, Window};

/// The cells of a meter: on a wide page, under [`WIDE`] columns, and in the
/// left of two columns.
const METER: (usize, usize, usize) = (24, 12, 16);
const NOTHING: &str =
    "No response in this session stated a limit or a reset time, so none is drawn.";

/// How much of a window is used, as a fraction.
fn fraction(window: &Window) -> Option<(u64, u64)> {
    match (window.used, window.left) {
        (Some(used), _) => Some((u64::from(used), 10_000)),
        (None, Some((left, of))) if of > 0 => Some((of.checked_sub(left)?, of)),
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
        () if part >= of => rounded.max(100),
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

/// `22 Dec 14:02`, `zone` seconds east of UTC.
fn stamp(at: u64, zone: i64) -> String {
    let local = i64::try_from(at).unwrap_or(i64::MAX).saturating_add(zone);
    let seconds = local.rem_euclid(86_400);
    let day = date::short(local.div_euclid(86_400));
    // `seconds` is in 0..86_400.
    let (hour, minute) = (
        seconds.div_euclid(3_600),
        seconds.div_euclid(60).rem_euclid(60),
    );
    format!("{day} {hour:02}:{minute:02}")
}

/// `5 hours` for a stated length, else the provider's name.
fn label(window: &Window) -> String {
    let Some(length) = window.length else {
        return crate::decide::escape(&window.name);
    };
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

/// One window as the columns say it.
struct Row {
    label: String,
    share: Option<(u64, u64)>,
    left: Option<String>,
    reset: Option<String>,
    /// Said instead of all the rest.
    over: Option<String>,
}

fn row(window: &Window, at: u64, about: &About) -> Row {
    let over = ends(window, at).filter(|end| *end <= about.now).map(|end| {
        let (stated, ended) = (stamp(at, about.zone), stamp(end, about.zone));
        format!("stated {stated} · that window ended {ended}")
    });
    Row {
        label: label(window),
        share: fraction(window),
        left: (window.left).map(|(left, of)| format!("{} of {} left", amount(left), amount(of))),
        reset: window.resets.as_ref().map(|resets| match resets {
            Resets::At(time) => format!("resets {}", stamp(*time, about.zone)),
            Resets::After(_, said) => format!("resets {} later", crate::decide::escape(said)),
        }),
        over,
    }
}

/// What the columns hold, and how wide each is.
#[derive(Clone, Copy)]
struct Columns {
    label: usize,
    meter: usize,
    used: bool,
    left: usize,
}

/// A row in one line, and its width.
fn line(row: &Row, columns: Columns, room: Room) -> Line {
    let mut line = Line::new(Tone::Plain, padded(&row.label, columns.label, room));
    if let Some((part, of)) = row.share {
        let filled = filled(part, of, columns.meter);
        line.push(Tone::Amber, &"▰".repeat(filled));
        line.push(
            Tone::Faint,
            &"▱".repeat(columns.meter.saturating_sub(filled)),
        );
        line.push(Tone::Plain, "  ");
        line.push(Tone::Strong, &format!("{:>3}%", percents(part, of)));
        if columns.used {
            line.push(Tone::Dim, " used");
        }
    } else {
        // A meter is at most 24 cells.
        let used = if columns.used { 5 } else { 0 };
        let blank = columns.meter.saturating_add(6).saturating_add(used);
        line.push(Tone::Plain, &spaces(blank));
    }
    if columns.left > 0 {
        let left = row.left.as_deref().unwrap_or_default();
        line.push(Tone::Plain, "   ");
        line.push(Tone::Dim, &padded(left, columns.left, room));
    }
    if let Some(reset) = &row.reset {
        line.push(Tone::Plain, "   ");
        line.push(Tone::Dim, reset);
    }
    line.truncate(line.text.trim_end().len());
    line
}

fn dim(out: &mut Vec<Line>, indent: usize, text: &str, room: Room) {
    let width = room.width.saturating_sub(indent);
    for (joins, part) in layout::joined(text, width, room.measure) {
        let mut line = Line::new(Tone::Plain, spaces(indent));
        line.push(Tone::Dim, &part);
        out.push(line.laid(indent, joins));
    }
}

/// An ended window: when it was stated and when it ended, under its label.
fn over(out: &mut Vec<Line>, row: &Row, text: &str, label: usize, room: Room) {
    if label.saturating_add(cells(text, room)) <= room.width {
        let mut line = Line::new(Tone::Plain, padded(&row.label, label, room));
        line.push(Tone::Dim, text);
        out.push(line);
    } else {
        out.push(Line::new(Tone::Plain, row.label.clone()));
        dim(out, MARGIN, text, room);
    }
}

/// The rows in one line each, as wide as the room allows.
fn table(out: &mut Vec<Line>, rows: &[Row], label: usize, screen: usize, room: Room) {
    let meter = if screen >= WIDE { METER.0 } else { METER.1 };
    let left = (rows.iter())
        .filter_map(|row| row.left.as_deref())
        .map(|left| cells(left, room))
        .max()
        .unwrap_or(0);
    let all = Columns {
        label,
        meter,
        used: true,
        left,
    };
    let bare = Columns { used: false, ..all };
    let shortest = Columns { left: 0, ..bare };
    let fits = |columns: &Columns| {
        (rows.iter().filter(|row| row.over.is_none()))
            .all(|row| cells(&line(row, *columns, room).text, room) <= room.width)
    };
    let columns = [all, bare, shortest].into_iter().find(fits);
    for row in rows {
        match (&row.over, columns) {
            (Some(text), _) => over(out, row, text, label, room),
            (None, Some(columns)) => out.push(line(row, columns, room)),
            // Too narrow for one line: the reset goes under the share.
            (None, None) => {
                let above = Row {
                    reset: None,
                    label: row.label.clone(),
                    share: row.share,
                    left: None,
                    over: None,
                };
                out.push(line(&above, shortest, room));
                if let Some(reset) = &row.reset {
                    dim(out, label.min(room.width.div_euclid(2)), reset, room);
                }
            }
        }
    }
}

/// The rows of the left of two columns: the meter and the share, and under
/// them what is left and the reset.
fn stacked(out: &mut Vec<Line>, rows: &[Row], label: usize, room: Room) {
    for row in rows {
        if let Some(text) = &row.over {
            over(out, row, text, label, room);
            continue;
        }
        let first = Row {
            label: row.label.clone(),
            share: row.share,
            left: None,
            reset: None,
            over: None,
        };
        let columns = Columns {
            label,
            meter: METER.2,
            used: false,
            left: 0,
        };
        out.push(line(&first, columns, room));
        let both: Vec<&str> = [&row.left, &row.reset]
            .into_iter()
            .filter_map(Option::as_deref)
            .collect();
        if label.saturating_add(cells(&both.join(" · "), room)) <= room.width {
            dim(out, label, &both.join(" · "), room);
        } else {
            for part in both {
                dim(out, label, part, room);
            }
        }
    }
}

/// Where the statement shown came from.
enum From<'a> {
    Request(String, u64, &'a Stated),
    Earlier(&'a Stated),
}

/// The newest statement of this session; before its first request, the
/// newest the record holds for this sign-in.
fn stated<'a>(scene: &'a Scene, about: &'a About) -> Option<From<'a>> {
    if let Some((agent, request, stated)) = &scene.limits {
        let name = (scene.agents.iter()).find(|row| row.agent == *agent);
        let name = name.map_or_else(String::new, |row| crate::decide::escape(&row.name));
        return Some(From::Request(name, *request, stated));
    }
    if scene.agents.iter().any(|row| row.spent.requests > 0) {
        return None;
    }
    let via = match about.sign_in.as_ref()? {
        SignIn::Plan { .. } => "plan",
        SignIn::Key => "key",
    };
    let super::Record::Read(past) = &about.record else {
        return None;
    };
    past.stated.get(via).map(From::Earlier)
}

/// The heading, with who stated what is drawn at its right, or how the
/// operator is signed in.
fn heading(from: Option<&From<'_>>, about: &About, split: bool, room: Room) -> Line {
    let right = match from {
        Some(From::Request(name, request, stated)) => {
            let at = stamp(stated.at, about.zone);
            let which = format!("request {request} of {name} · {at}");
            vec![format!("as OpenAI stated them with {which}"), which, at]
        }
        Some(From::Earlier(stated)) => {
            let at = stamp(stated.at, about.zone);
            let which = format!("in an earlier session · {at}");
            vec![format!("as OpenAI stated them {which}"), which, at]
        }
        // Beside the calendar the tab row already names the sign-in.
        None if !split => match &about.sign_in {
            Some(SignIn::Plan { .. }) => vec![format!("OpenAI · {PLAN}")],
            Some(SignIn::Key) => vec!["OpenAI · API key".to_owned()],
            None => Vec::new(),
        },
        None => Vec::new(),
    };
    // A heading ends two cells inside the room it is given: the block's edge.
    let edged = Room {
        width: room.width.saturating_add(MARGIN),
        ..room
    };
    ended(Line::new(Tone::Strong, "Limits"), &right, edged)
}

/// The refusal for a limit, in the provider's words.
fn refusal(out: &mut Vec<Line>, about: &About, room: Room) {
    let Some((name, request, words)) = &about.refused else {
        return;
    };
    let head = crate::decide::escape(&format!("✗ request {request} of {name} refused:"));
    let words = crate::decide::escape(words);
    if (cells(&head, room).saturating_add(cells(&words, room))).saturating_add(1) <= room.width {
        let mut line = Line::new(Tone::Bad, head);
        line.push(Tone::Plain, &format!(" {words}"));
        out.push(line);
        return;
    }
    for text in [(Tone::Bad, head), (Tone::Plain, words)] {
        let rows = layout::joined(&text.1, room.width, room.measure);
        out.extend((rows.into_iter()).map(|(joins, row)| Line::new(text.0, row).laid(0, joins)));
    }
}

/// The status box's field (#885): the window of the largest share among
/// those at 90% or more that has not ended, by its short label.
pub fn nearly(stated: &Stated, now: u64) -> Option<String> {
    let full = (stated.windows.iter())
        .filter(|window| ends(window, stated.at).is_none_or(|end| end > now))
        .filter_map(|window| Some((window, fraction(window)?)))
        // A u64 by 10, or by another u64, fits in a u128.
        .filter(|(_, (part, of))| {
            u128::from(*part).saturating_mul(10) >= u128::from(*of).saturating_mul(9)
        });
    let (window, (part, of)) = full.max_by(|(_, a), (_, b)| {
        let cross = |share: u64, of: u64| u128::from(share).saturating_mul(u128::from(of));
        cross(a.0, b.1).cmp(&cross(b.0, a.1))
    })?;
    Some(format!("{} {}%", brief(window), percents(part, of)))
}

/// `5 h` or `7 d` for a stated length, else the provider's name.
fn brief(window: &Window) -> String {
    let short = window.length.and_then(|length| {
        [(86_400, "d"), (3_600, "h"), (60, "min")]
            .into_iter()
            .find(|(size, _)| length >= *size && length.is_multiple_of(*size))
            .map(|(size, unit)| format!("{} {unit}", length.div_euclid(size)))
    });
    short.unwrap_or_else(|| crate::decide::escape(&window.name))
}

/// The section, `room` wide, on a screen `screen` wide; `split` in the
/// left of two columns.
pub(super) fn rows(
    scene: &Scene,
    about: &About,
    (screen, split): (usize, bool),
    room: Room,
) -> Vec<Line> {
    let from = stated(scene, about);
    let mut out = vec![heading(from.as_ref(), about, split, room)];
    if about.sign_in.is_none() && from.is_none() {
        dim(&mut out, 0, "not signed in · /login", room);
        return out;
    }
    refusal(&mut out, about, room);
    let windows = from.as_ref().map(|from| match from {
        From::Request(_, _, stated) | From::Earlier(stated) => stated,
    });
    match windows {
        Some(stated) => {
            // Two columns leave no room beside the heading for who said it.
            if split {
                let who = match &from {
                    Some(From::Request(name, request, _)) => {
                        format!("stated with request {request} of {name}")
                    }
                    _ => "stated in an earlier session".to_owned(),
                };
                dim(&mut out, 0, &who, room);
            }
            let rows: Vec<Row> = (stated.windows.iter())
                .map(|window| row(window, stated.at, about))
                .collect();
            let label = (rows.iter())
                .map(|row| cells(&row.label, room))
                .max()
                .unwrap_or(0)
                .saturating_add(MARGIN);
            if split {
                stacked(&mut out, &rows, label, room);
            } else {
                table(&mut out, &rows, label, screen, room);
            }
        }
        None if about.refused.is_some() => {
            dim(&mut out, 0, "No response stated when it resets.", room);
        }
        None => dim(&mut out, 0, NOTHING, room),
    }
    // The limit set for this app is seen and changed on the plan's page.
    match &about.sign_in {
        Some(SignIn::Plan { page }) => {
            let yours = format!("Your plan's use, and the limit you set for this app: {page}");
            dim(&mut out, 0, &yours, room);
        }
        Some(SignIn::Key) if windows.is_none() => {
            if let Some(page) = &about.key_page {
                dim(&mut out, 0, &format!("Your key's limits: {page}"), room);
            }
        }
        _ => {}
    }
    out
}
