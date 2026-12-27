//! The rows above the plan: its name and place, or its word, and the goal.
use crate::cells::{Room, cells, fit};
use crate::line::{Line, Tone};
use writfold_domain::plan_view::{How, Plan, PlanView, Shape, State, Step};

use super::{About, words::safe};

pub(super) fn rule(room: Room) -> Line {
    let wide = (room.measure)('─').max(1);
    let count = room.width.checked_div(wide).unwrap_or(0);
    Line::new(Tone::Faint, "─".repeat(count))
}

/// `left`, then `right` at the right edge where both fit.
pub(super) fn ended(mut left: Line, right: &[(Tone, String)], room: Room) -> Line {
    let used = cells(&left.text, room.measure);
    let need: usize = right.iter().map(|(_, t)| cells(t, room.measure)).sum();
    if need == 0 {
        return left;
    }
    let taken = used.saturating_add(need).saturating_add(2);
    let gap = room.width.saturating_sub(taken).max(1);
    left.push(Tone::Plain, &" ".repeat(gap));
    for (tone, text) in right {
        left.push(*tone, text);
    }
    left
}

/// The gates and records a done step no longer holds by.
pub(super) fn lost(step: &Step) -> Vec<String> {
    let gates = (step.gates.iter())
        .filter(|g| !g.met && !matches!(g.state, State::Later | State::Judging))
        .map(|g| safe(&g.id));
    let premises = (step.premises.iter()).map(|p| format!("record {}", safe(&p.record)));
    gates.chain(premises).collect()
}

/// The first step that no longer holds, and by what.
fn stale_what(plan: &Plan) -> String {
    (plan.steps.iter().find(|s| s.stale))
        .map(|step| format!("{}: {}", safe(&step.name), lost(step).join(", ")))
        .unwrap_or_default()
}

fn exceptions(plan: &Plan) -> String {
    let counts = [
        (plan.counts.skipped, "skipped"),
        (plan.counts.waived, "waived"),
        (plan.counts.attested, "attested"),
    ];
    let said: Vec<String> = (counts.iter())
        .filter(|(n, _)| *n > 0)
        .map(|(n, what)| format!("{n} {what}"))
        .collect();
    said.join(", ")
}

fn first_open(plan: &Plan) -> String {
    let open = (plan.steps.iter()).position(|s| matches!(s.how, How::Current | How::Later));
    open.map(|at| {
        let at = at.saturating_add(1);
        format!("step {at} of {} open", plan.steps.len())
    })
    .unwrap_or_default()
}

/// What stands before the word, then the word with its tone.
fn word(plan: &Plan) -> (String, Tone, String) {
    let (before, tone, word) = match plan.word.as_str() {
        "complete" => (String::new(), Tone::Good, "✓ complete"),
        "complete-with-exceptions" => (exceptions(plan), Tone::Plain, "complete, with exceptions"),
        "complete-stale" => (stale_what(plan), Tone::Warn, "! complete, but stale"),
        "closed-incomplete" => (first_open(plan), Tone::Warn, "! closed, incomplete"),
        _ => {
            let place = plan.place().map(|(at, of)| format!("step {at} of {of}"));
            return (String::new(), Tone::Plain, place.unwrap_or_default());
        }
    };
    (before, tone, word.to_owned())
}

fn placed(plan: &Plan, about: &About) -> Vec<(Tone, String)> {
    let (before, tone, mut said) = word(plan);
    if let Some(news) = &about.news {
        return vec![(Tone::Host, format!("◆ {} · ", safe(news))), (tone, said)];
    }
    if !before.is_empty() {
        said = format!("{before}   {said}");
    }
    let mut out = vec![(tone, said)];
    if plan.place().is_some() && plan.counts.stale > 0 {
        out.push((Tone::Warn, format!("   ! {} stale", plan.counts.stale)));
    }
    out
}

pub(super) fn title(view: &PlanView, about: &About, room: Room) -> Line {
    let mut left = Line::parts(&[(Tone::Plain, "  "), (Tone::Strong, "Plan")]);
    let right = match &view.shape {
        Shape::Plan(plan) => {
            let names = safe(&plan.templates.join(", "));
            left.push(Tone::Dim, &format!("  {names}"));
            placed(plan, about)
        }
        Shape::NoPlan { .. } => vec![(Tone::Dim, "no plan".to_owned())],
        Shape::Unreadable { .. } => vec![(Tone::Bad, "✗ no order".to_owned())],
        Shape::NoRun => Vec::new(),
    };
    ended(left, &right, room)
}

pub(super) fn goal(about: &About, room: Room) -> Option<Line> {
    let (words, right) = about.goal.as_ref()?;
    let need = cells(right, room.measure).saturating_add(12);
    let narrowed = Room {
        width: room.width.saturating_sub(need).max(8),
        ..room
    };
    let words = fit(&safe(words), narrowed);
    let mut left = Line::parts(&[(Tone::Dim, "  goal  ")]);
    left.push(Tone::Strong, &words);
    Some(ended(left, &[(Tone::Dim, safe(right))], room))
}
