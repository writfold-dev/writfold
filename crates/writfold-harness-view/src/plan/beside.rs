//! From 140 columns: the spine at the left and, at the right, the step
//! under the cursor in full.
use crate::cells::{Room, cells, fit_line, pad};
use crate::line::{Line, Tone};
use writfold_domain::plan_view::{How, Step};

use super::spine::Seen;
use super::words::{self, safe};
use super::{Item, Row, fold};

/// The cells of the spine.
const LEFT: usize = 80;

/// The step's name, word and place, and what it came after.
fn over(seen: &Seen<'_>, at: usize, step: &Step) -> Vec<Line> {
    let (_, (word, tone)) = words::step(step);
    let mut head = Line::parts(&[(Tone::Strong, &safe(&step.name))]);
    head.push(Tone::Plain, "   ");
    head.push(tone, &word);
    let of = seen.plan.steps.len();
    head.push(
        Tone::Dim,
        &format!("   step {} of {of}", at.saturating_add(1)),
    );
    let mut out = vec![head];
    let before = at.checked_sub(1).and_then(|p| seen.plan.steps.get(p));
    if let Some(before) = before
        && let How::Done { recorded, .. } = &before.how
    {
        let when = words::time(recorded, seen.about.zone).unwrap_or_default();
        let said = format!("after {}, closed {when}", safe(&before.name));
        out.push(Line::new(Tone::Dim, said));
    }
    out
}

fn detail(seen: &Seen<'_>, at: usize, step: &Step) -> Vec<Line> {
    let mut out = over(seen, at, step);
    out.push(Line::new(Tone::Plain, ""));
    let room = Room {
        width: seen.room.width.saturating_sub(LEFT),
        ..seen.room
    };
    let right = Seen { room, ..*seen };
    out.extend((right.detail(at, step).into_iter()).map(|(_, line)| spineless(&line)));
    out.push(Line::new(Tone::Plain, ""));
    let names = safe(&seen.plan.templates.join(", "));
    out.push(Line::new(Tone::Dim, format!("from      the plan {names}")));
    let after: Vec<String> = (seen.plan.steps.iter())
        .skip(at.saturating_add(1))
        .map(|s| safe(&s.name))
        .collect();
    if !after.is_empty() {
        let after = format!("after it  {}", after.join(", "));
        out.push(Line::new(Tone::Dim, after));
    }
    out
}

/// A row of an open step without the spine's stroke and its indent.
fn spineless(line: &Line) -> Line {
    let mut out = Line::new(Tone::Plain, "");
    for (tone, text) in line.runs().skip(3) {
        out.push(tone, text);
    }
    out
}

/// The step the right half shows.
fn chosen(seen: &Seen<'_>) -> usize {
    match seen.cursor {
        Some(Item::Step(at) | Item::Gate(at, _) | Item::Fold(at)) => at,
        _ => seen.current().unwrap_or(0),
    }
}

pub(super) fn rows(seen: &Seen<'_>, height: usize) -> Vec<Row> {
    let left = fold::fitted(seen, height);
    let at = chosen(seen);
    let right = (seen.plan.steps.get(at))
        .map(|step| detail(seen, at, step))
        .unwrap_or_default();
    let room = Room {
        width: LEFT,
        ..seen.room
    };
    let count = left.len().max(right.len().min(height));
    let mut left = left.into_iter();
    let mut right = right.into_iter();
    (0..count)
        .map(|_| {
            let blank = || (None, Line::new(Tone::Plain, ""));
            let (item, line) = left.next().unwrap_or_else(blank);
            let mut line = fit_line(line, room);
            let used = cells(&line.text, room.measure);
            let gap = pad("", LEFT.saturating_sub(used), room.measure);
            line.push(Tone::Plain, &gap);
            line.push(Tone::Faint, "│   ");
            if let Some(beside) = right.next() {
                for (tone, text) in beside.runs() {
                    line.push(tone, text);
                }
            }
            (item, line)
        })
        .collect()
}
