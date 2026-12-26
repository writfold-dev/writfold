//! The screen's keys: they move, open and close what is shown, and name
//! the record to read. None changes a plan.
use writfold_domain::plan_view::{How, PlanView, Shape, Step};

use super::{Frame, Item, Reading};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Key {
    Up,
    Down,
    PageUp,
    PageDown,
    Top,
    Bottom,
    /// `c`: back to the current step, and follow it.
    Current,
    Enter,
}

/// What the host does after a key.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Action {
    Stay,
    /// Show this file of the KB in the pager.
    Record(String),
    /// Show this plan template in the pager.
    Template(String),
}

/// `page` is the rows a page moves by.
fn moved(reading: &mut Reading, frame: &Frame, key: Key, page: usize) {
    let items = &frame.items;
    let Some(last) = items.len().checked_sub(1) else {
        return;
    };
    let at = (frame.cursor)
        .and_then(|c| items.iter().position(|i| *i == c))
        .unwrap_or(0);
    let to = match key {
        Key::Up => at.saturating_sub(1),
        Key::Down => at.saturating_add(1),
        Key::PageUp => at.saturating_sub(page),
        Key::PageDown => at.saturating_add(page),
        Key::Top => 0,
        Key::Bottom => last,
        Key::Current | Key::Enter => at,
    };
    reading.cursor = items.get(to.min(last)).copied();
}

/// `enter` on a step: open it, and on an open one read its record.
fn on_step(reading: &mut Reading, at: usize, step: &Step, current: bool) -> Action {
    if !current && !reading.opened.contains(&at) && step.how != How::Later {
        reading.opened.push(at);
        return Action::Stay;
    }
    Action::Record(step.record.clone())
}

fn entered(view: &PlanView, reading: &mut Reading, item: Item) -> Action {
    match (&view.shape, item) {
        (Shape::Plan(plan), Item::Step(at)) => {
            let current = plan.place().is_some_and(|(n, _)| n == at.saturating_add(1));
            (plan.steps.get(at)).map_or(Action::Stay, |step| on_step(reading, at, step, current))
        }
        (Shape::Plan(plan), Item::Gate(at, n)) => (plan.steps.get(at))
            .and_then(|step| step.gates.get(n)?.evidence.clone())
            .map_or(Action::Stay, Action::Record),
        (_, Item::Fold(from)) => {
            reading.unfolded.push(from);
            reading.cursor = Some(Item::Step(from));
            Action::Stay
        }
        (Shape::NoPlan { templates, .. }, Item::Template(at)) => {
            (templates.get(at)).map_or(Action::Stay, |t| Action::Template(t.file.clone()))
        }
        _ => Action::Stay,
    }
}

/// Apply `key` to what `frame` showed of `view`.
pub fn key(view: &PlanView, reading: &mut Reading, frame: &Frame, key: Key, page: usize) -> Action {
    match key {
        Key::Current => reading.cursor = None,
        Key::Enter => {
            if let Some(item) = frame.cursor {
                return entered(view, reading, item);
            }
        }
        other @ (Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Top | Key::Bottom) => {
            moved(reading, frame, other, page)
        }
    }
    Action::Stay
}
