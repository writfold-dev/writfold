//! The Overview (#884): the limits, the calendar, this session and the models.
//! From 96 columns the calendar stands at the right and the others at the
//! left; below, the sections stand in one column.
use super::{
    About, MARGIN, PLAN, SignIn, cells, days, ended,
    models::{largest, padded, shares},
    past::{Record, nothing},
    session::short,
    spaces,
};
use crate::{
    layout::Room,
    line::{Line, Tone},
    models::tokens,
    scene::{AgentRow, Scene},
};
use writfold_harness::id::AgentId;

/// From this width the page has two columns.
const SPLIT: usize = 96;
/// The cells of the left column.
const LEFT: usize = 39;
/// The column of this session's names.
const NAME: usize = 11;

fn titled(title: &str, right: &[String], room: Room) -> Line {
    ended(Line::new(Tone::Strong, title), right, room)
}

/// `text` wrapped under no margin: a column sets its own.
fn sentence(out: &mut Vec<Line>, tone: Tone, text: &str, room: Room) {
    let rows = crate::layout::joined(text, room.width, room.measure);
    out.extend((rows.into_iter()).map(|(joins, row)| Line::new(tone, row).laid(0, joins)));
}

/// The heading and the calendar, in a block `width` cells wide.
fn activity(about: &About, width: usize, room: Room) -> Vec<Line> {
    let inner = Room { width, ..room };
    // A heading ends two cells inside the room it is given: the block's edge.
    let edged = Room {
        width: width.saturating_add(MARGIN),
        ..room
    };
    let right = match &about.record {
        Record::Read(past) => days::spanned(past, width),
        Record::Reading | Record::Off | Record::Unreadable(_) => Vec::new(),
    };
    let mut out = vec![titled("Activity", &right, edged)];
    if let Some(why) = &about.unrecorded {
        let text = format!("days  not recorded: {why}");
        sentence(&mut out, Tone::Warn, &crate::decide::escape(&text), inner);
    }
    if let Some(why) = nothing(&about.record) {
        sentence(&mut out, Tone::Dim, &why, inner);
    } else if let Record::Read(past) = &about.record
        && let Some(began) = past.first
    {
        out.extend(days::calendar(past, began, about.cells, inner));
    }
    out
}

/// A name in its column and what is said of it; on a narrow row, under it.
fn named(out: &mut Vec<Line>, name: &str, tone: Tone, text: &str, room: Room) {
    let mut line = Line::new(tone, padded(name, NAME, room));
    if cells(text, room).saturating_add(NAME) <= room.width {
        line.push(Tone::Plain, text);
        out.push(line);
    } else {
        line.truncate(line.text.trim_end().len());
        out.push(line);
        sentence(out, Tone::Plain, &format!("  {text}"), room);
    }
}

/// The session in a few words: the context, and a row for each agent.
fn this_session(scene: &Scene, about: &About, room: Room) -> Vec<Line> {
    let mut out = vec![Line::new(Tone::Strong, "This session")];
    let asked: Vec<&AgentRow> = (scene.agents.iter())
        .filter(|row| row.spent.requests > 0)
        .collect();
    if asked.is_empty() {
        sentence(&mut out, Tone::Dim, "no request yet this session", room);
        return out;
    }
    if let Some(used) = scene.context(AgentId::MAIN) {
        let size = match about.window {
            Some(window) => {
                let share = crate::status::percent(used, window).unwrap_or(0);
                format!("{} of {} · {share}%", short(used), tokens(window))
            }
            None => short(used),
        };
        named(&mut out, "context", Tone::Dim, &size, room);
    }
    for row in asked {
        let tone = if row.parent.is_none() {
            Tone::Strong
        } else {
            Tone::Amber
        };
        let spent = &row.spent;
        let requests = match spent.granted {
            Some(granted) => format!("{} of {granted}", spent.requests),
            None if spent.requests == 1 => "1 request".to_owned(),
            None => format!("{} requests", spent.requests),
        };
        let read = match spent.used.input {
            Some(input) => format!("{} in", short(input)),
            None => "not reported".to_owned(),
        };
        let name = crate::decide::escape(&row.name);
        named(&mut out, &name, tone, &format!("{requests} · {read}"), room);
    }
    out
}

/// Why the list is empty, in a few words: Activity says it in full.
fn briefly(record: &Record) -> Option<&'static str> {
    Some(match record {
        Record::Reading => "reading the record…",
        Record::Off => "the record is off",
        Record::Unreadable(_) => "the record cannot be read",
        Record::Read(past) if past.first.is_none() => "nothing recorded yet",
        Record::Read(_) => return None,
    })
}

/// What is true of limits without a reader of them (#881): a plan's
/// responses state none, and those an API key's responses state are not
/// read yet. No meter and no number is drawn.
fn limits(about: &About, room: Room) -> Vec<Line> {
    // A heading ends two cells inside the room it is given: the block's edge.
    let edged = Room {
        width: room.width.saturating_add(MARGIN),
        ..room
    };
    // Beside the calendar the tab row already names the sign-in.
    let how = match &about.sign_in {
        Some(SignIn::Plan { .. }) if room.width > LEFT => vec![format!("OpenAI · {PLAN}")],
        Some(SignIn::Key) if room.width > LEFT => vec!["OpenAI · API key".to_owned()],
        _ => Vec::new(),
    };
    let mut out = vec![titled("Limits", &how, edged)];
    match &about.sign_in {
        Some(SignIn::Plan { page }) => {
            let none = "OpenAI states no limit in its responses, so none is drawn.";
            sentence(&mut out, Tone::Dim, none, room);
            let yours = format!("Your plan's use, and this app's limit: {page}");
            sentence(&mut out, Tone::Dim, &yours, room);
        }
        Some(SignIn::Key) => sentence(
            &mut out,
            Tone::Dim,
            "OpenAI's limits are not read yet.",
            room,
        ),
        None => sentence(&mut out, Tone::Dim, "not signed in · /login", room),
    }
    out
}

/// The models of the whole record, the most used first.
fn by_model(record: &Record, room: Room) -> Vec<Line> {
    let mut out = vec![Line::new(Tone::Strong, "By model")];
    if let Some(why) = briefly(record) {
        sentence(&mut out, Tone::Dim, why, room);
        return out;
    }
    let Record::Read(past) = record else {
        return out;
    };
    let models = largest(past);
    let shares = shares(&models.iter().map(|m| m.tokens()).collect::<Vec<_>>());
    // The tokens take seven cells after a gap, the share four after two.
    let name = room.width.min(LEFT).saturating_sub(15);
    for (model, share) in models.iter().zip(shares) {
        let tokens = short(model.tokens());
        let blank = 7_usize.saturating_sub(cells(&tokens, room));
        let text = format!(" {}{tokens}  {share:>3}%", spaces(blank));
        let mut line = Line::new(
            Tone::Plain,
            padded(&crate::decide::escape(&model.name), name, room),
        );
        line.push(Tone::Plain, &text);
        out.push(line);
    }
    out
}

/// A block's row under the margin, from column `at`.
fn placed(line: &mut Line, at: usize, row: &Line, room: Room) {
    line.push(
        Tone::Plain,
        &spaces(at.saturating_sub(cells(&line.text, room))),
    );
    row.runs().for_each(|(tone, text)| line.push(tone, text));
}

fn beside(left: &[Line], right: &[Line], room: Room) -> Vec<Line> {
    let rows = left.len().max(right.len());
    (0..rows)
        .map(|at| {
            let mut line = Line::new(Tone::Plain, "");
            if let Some(row) = left.get(at) {
                placed(&mut line, MARGIN, row, room);
            }
            if let Some(row) = right.get(at) {
                placed(&mut line, MARGIN + LEFT, row, room);
            }
            line
        })
        .collect()
}

pub(super) fn rows(scene: &Scene, about: &About, room: Room) -> Vec<Line> {
    let blank = Line::new(Tone::Plain, "");
    let mut out = vec![blank.clone()];
    if room.width >= SPLIT {
        let narrow = Room {
            width: LEFT - 1,
            ..room
        };
        let mut left = limits(about, narrow);
        left.push(blank.clone());
        left.extend(this_session(scene, about, narrow));
        left.push(blank);
        left.extend(by_model(&about.record, narrow));
        let width = room.width.saturating_sub(MARGIN * 2 + LEFT);
        out.extend(beside(&left, &activity(about, width, room), room));
        return out;
    }
    let inner = Room {
        width: room.width.saturating_sub(MARGIN),
        ..room
    };
    let mut sections = limits(about, inner);
    sections.push(blank.clone());
    sections.extend(activity(about, inner.width, room));
    sections.push(blank.clone());
    sections.extend(this_session(scene, about, inner));
    sections.push(blank);
    sections.extend(by_model(&about.record, inner));
    out.extend(beside(&sections, &[], room));
    out
}
