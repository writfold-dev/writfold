//! `/show-plan`: the plan of the run on a screen of its own (#1654), a
//! spine from the first step to the last with each step's gates beside it.
//! It draws what `kb plan status --gates` says, from typed facts
//! ([`writfold_domain::plan_view`]); it judges nothing and changes nothing.
use crate::cells::{Room, cells, fit_line, pad};
use crate::line::{Fill, Line, Tone};
use crate::status::{self, Held, Pressed};
use writfold_domain::plan_view::{PlanView, Shape};

mod beside;
mod fold;
mod head;
mod keys;
mod other;
mod spine;
mod words;

#[cfg(test)]
mod tests;

pub use keys::{Action, Key, key};

/// From this width the step under the cursor stands beside the spine.
const BESIDE: usize = 140;

/// What the cursor can stand on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Item {
    Step(usize),
    /// A gate of an open step: the step, then the gate.
    Gate(usize, usize),
    /// Folded steps, by the first of them.
    Fold(usize),
    Template(usize),
}

/// Where the operator is on the screen.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Reading {
    /// `None` follows the current step.
    pub cursor: Option<Item>,
    /// Steps opened by `enter`; the current one is open without it.
    pub opened: Vec<usize>,
    /// Folds opened by `enter`, by their first step.
    pub unfolded: Vec<usize>,
}

/// What the host says beside the plan itself.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct About {
    /// The goal's words and what its row says at the right.
    pub goal: Option<(String, String)>,
    /// When the gates were judged, as the operator's clock reads.
    pub judged: Option<String>,
    /// A turn is running.
    pub working: bool,
    /// What just changed, for the first row.
    pub news: Option<String>,
    /// The operator's seconds east of UTC.
    pub zone: i64,
}

/// The screen: its rows, and what the cursor can stand on in order.
#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub lines: Vec<Line>,
    pub items: Vec<Item>,
    pub cursor: Option<Item>,
}

/// One row of the body and the item it stands for.
type Row = (Option<Item>, Line);

/// Where the cursor is: where it was put, else on the current step.
pub fn cursor(view: &PlanView, reading: &Reading) -> Option<Item> {
    reading.cursor.or_else(|| match &view.shape {
        Shape::Plan(plan) => Some(Item::Step(
            (plan.place()).map_or(0, |(at, _)| at.saturating_sub(1)),
        )),
        Shape::NoPlan { templates, .. } => (!templates.is_empty()).then_some(Item::Template(0)),
        Shape::NoRun | Shape::Unreadable { .. } => None,
    })
}

/// The whole screen at `room.width` by `height` rows.
pub fn screen(
    view: &PlanView,
    reading: &Reading,
    about: &About,
    room: Room,
    height: usize,
) -> Frame {
    let cursor = cursor(view, reading);
    let mut lines = vec![head::title(view, about, room), head::rule(room)];
    if matches!(view.shape, Shape::Plan(_))
        && let Some(goal) = head::goal(about, room)
    {
        lines.extend([Line::new(Tone::Plain, ""), goal]);
    }
    lines.push(Line::new(Tone::Plain, ""));
    // The rule over the keys and the keys.
    let body_height = height.saturating_sub(lines.len().saturating_add(2));
    let body = match &view.shape {
        Shape::Plan(plan) => {
            let seen = spine::Seen {
                plan,
                reading,
                cursor,
                about,
                room,
            };
            match room.width >= BESIDE {
                true => beside::rows(&seen, body_height),
                false => fold::fitted(&seen, body_height),
            }
        }
        other @ (Shape::NoRun | Shape::NoPlan { .. } | Shape::Unreadable { .. }) => {
            other::rows(other, cursor, room)
        }
    };
    let items = body.iter().filter_map(|(item, _)| *item).collect();
    let body = fold::window(body, cursor, body_height);
    let folded = body.folded;
    let filled = body.rows.len();
    lines.extend(body.rows.into_iter().map(|(item, line)| {
        match item.is_some() && item == cursor {
            true => band(line, room),
            false => line,
        }
    }));
    let blank = body_height.saturating_sub(filled);
    lines.extend((0..blank).map(|_| Line::new(Tone::Plain, "")));
    lines.push(head::rule(room));
    lines.push(keys(view, about, folded, room));
    lines.truncate(height);
    let fitted: Vec<Line> = lines.into_iter().map(|l| fit_line(l, room)).collect();
    crate::cells::assert_frame(&fitted, room, &crate::cells::Declared::default());
    Frame {
        lines: fitted,
        items,
        cursor,
    }
}

/// The row the cursor is on: its band runs as far as the rules do.
fn band(line: Line, room: Room) -> Line {
    let mut line = fit_line(line, room);
    let gap = room.width.saturating_sub(cells(&line.text, room.measure));
    line.push(Tone::Plain, &pad("", gap, room.measure));
    line.filled(Fill::Focus)
}

/// The last row: the keys and, ending where the title does, when it was
/// judged.
fn keys(view: &PlanView, about: &About, folded: usize, room: Room) -> Line {
    let all = status::hints(Held::Plan);
    let plan = matches!(view.shape, Shape::Plan(_));
    let shown: Vec<_> = (all.into_iter())
        .filter(|hint| plan || !matches!(hint.keys, "c" | "r"))
        .collect();
    let leave = [Pressed::Ends, Pressed::Page];
    let said = words::footer(view, about, folded);
    let row = status::screen_row((&shown, &leave), &said, None, room);
    let text = row.text.trim_end();
    let Some(said) = said.iter().find(|form| text.ends_with(form.as_str())) else {
        return row;
    };
    let keys = text.len().saturating_sub(said.len());
    let mut out = Line::new(Tone::Plain, "");
    let mut at = 0_usize;
    for (tone, run) in row.runs() {
        let left = keys.saturating_sub(at).min(run.len());
        out.push(tone, run.get(..left).unwrap_or_default());
        at = at.saturating_add(run.len());
    }
    out.truncate(out.text.trim_end().len());
    head::ended(out, &[(Tone::Dim, said.clone())], room)
}
