//! A plan longer than the window: the rows between the steps go first,
//! then steps far from here are one row a group; what still does not fit
//! scrolls. The current step, its neighbours, every stale step, an opened
//! step and the step under the cursor are never folded.
use crate::cells::pad;
use crate::line::{Line, Tone};
use writfold_domain::plan_view::{Closed, How, Step};

use super::spine::Seen;
use super::words::safe;
use super::{Item, Row};

/// The rows of the body that are shown.
pub(super) struct Body {
    pub(super) rows: Vec<Row>,
    /// Steps that are folded away.
    pub(super) folded: usize,
}

fn keeps(seen: &Seen<'_>, at: usize, step: &Step) -> bool {
    step.stale
        || seen.current().is_some_and(|c| at.abs_diff(c) <= 1)
        || matches!(seen.cursor, Some(Item::Step(c) | Item::Gate(c, _)) if c == at)
        || seen.reading.opened.contains(&at)
}

/// The groups of at least two steps that may be folded, as first and last:
/// closed steps together, steps to come together.
fn groups(seen: &Seen<'_>) -> Vec<(usize, usize)> {
    let mut runs: Vec<(usize, usize, bool)> = Vec::new();
    let mut broken = true;
    for (at, step) in seen.plan.steps.iter().enumerate() {
        if keeps(seen, at, step) {
            broken = true;
            continue;
        }
        let later = step.how == How::Later;
        match runs.last_mut() {
            Some((_, to, kind)) if !broken && *kind == later => *to = at,
            _ => runs.push((at, at, later)),
        }
        broken = false;
    }
    (runs.into_iter())
        .filter(|(from, to, _)| to > from && !seen.reading.unfolded.contains(from))
        .map(|(from, to, _)| (from, to))
        .collect()
}

/// What a group of closed steps came to, or what a group to come asks.
fn summary(steps: &[Step]) -> String {
    if steps.first().is_some_and(|s| s.how == How::Later) {
        let mut names: Vec<String> = Vec::new();
        for gate in steps.iter().flat_map(|s| &s.gates) {
            let name = safe(&gate.id);
            if !names.contains(&name) {
                names.push(name);
            }
        }
        return names.join(", ");
    }
    let mut said = Vec::new();
    for closed in [Closed::Passed, Closed::Attested, Closed::Waived] {
        let n = (steps.iter())
            .filter(|s| matches!(&s.how, How::Done { closed: c, .. } if *c == closed))
            .count();
        if n > 0 {
            said.push(format!("{n} {}", closed.word()));
        }
    }
    let skipped = (steps.iter())
        .filter(|s| matches!(s.how, How::Skipped { .. }))
        .count();
    if skipped > 0 {
        said.push(format!("{skipped} skipped"));
    }
    said.join(", ")
}

fn row(seen: &Seen<'_>, from: usize, to: usize) -> Row {
    let steps = seen.plan.steps.get(from..=to).unwrap_or_default();
    let item = Item::Fold(from);
    let mark = if seen.cursor == Some(item) {
        "❯ "
    } else {
        "  "
    };
    let mut line = Line::new(Tone::Accent, mark);
    let (sign, tone, what) = match steps.first().is_some_and(|s| s.how == How::Later) {
        true => ("○", Tone::Faint, "later"),
        false => ("✓", Tone::Good, "closed"),
    };
    line.push(tone, sign);
    let numbers = format!("{}–{}", from.saturating_add(1), to.saturating_add(1));
    line.push(Tone::Dim, &format!(" {numbers:<6} "));
    let name = |step: Option<&Step>| step.map(|s| safe(&s.name)).unwrap_or_default();
    let names = format!("{} … {}", name(steps.first()), name(steps.last()));
    line.push(Tone::Dim, &pad(&names, 19, seen.room.measure));
    let count = format!(" {} {what}", steps.len());
    line.push(Tone::Dim, &pad(&count, 14, seen.room.measure));
    line.push(Tone::Dim, &format!(" {}", summary(steps)));
    (Some(item), line)
}

fn laid(seen: &Seen<'_>, folds: &[(usize, usize)], airy: bool) -> Vec<Row> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(step) = seen.plan.steps.get(at) {
        let last = match folds.iter().find(|(from, _)| *from == at) {
            Some((from, to)) => {
                out.push(row(seen, *from, *to));
                *to
            }
            None => {
                out.extend(seen.step(at, step));
                at
            }
        };
        out.extend(seen.join(last, airy));
        at = last.saturating_add(1);
    }
    out
}

/// The spine in `height` rows, as far as folding gets it there.
pub(super) fn fitted(seen: &Seen<'_>, height: usize) -> Vec<Row> {
    let rows = laid(seen, &[], true);
    if rows.len() <= height {
        return rows;
    }
    let tight = laid(seen, &[], false);
    if tight.len() <= height {
        return tight;
    }
    let folds = groups(seen);
    let open = laid(seen, &folds, true);
    match open.len() <= height {
        true => open,
        false => laid(seen, &folds, false),
    }
}

/// The number of steps a fold's row stands for, from its numbers.
fn folded_in(text: &str) -> Option<usize> {
    let numbers = text.split_whitespace().find(|w| w.contains('–'))?;
    let (from, to) = numbers.split_once('–')?;
    let (from, to): (usize, usize) = (from.parse().ok()?, to.parse().ok()?);
    Some(to.saturating_sub(from).saturating_add(1))
}

/// The rows shown of `rows`: all, or the window that holds the cursor.
pub(super) fn window(rows: Vec<Row>, cursor: Option<Item>, height: usize) -> Body {
    let folded = (rows.iter())
        .filter_map(|(item, line)| match item {
            Some(Item::Fold(_)) => folded_in(&line.text),
            _ => None,
        })
        .sum();
    let over = rows.len().saturating_sub(height);
    let at = (rows.iter())
        .position(|(item, _)| item.is_some() && *item == cursor)
        .unwrap_or(0);
    // A third of the window above the cursor, so what follows it shows.
    let above = height.checked_div(3).unwrap_or(0);
    let from = at.saturating_sub(above).min(over);
    Body {
        rows: rows.into_iter().skip(from).take(height).collect(),
        folded,
    }
}
