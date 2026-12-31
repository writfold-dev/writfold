//! A run with no plan, no run, and a plan that is no single order.
use crate::cells::{Room, pad, wrap};
use crate::line::{Line, Tone};
use writfold_domain::plan_view::{Shape, Template};

use super::words::safe;
use super::{Item, Row};

fn said(tone: Tone, text: &str, room: Room) -> Vec<Row> {
    let width = room.width.saturating_sub(2).max(1);
    (wrap(text, width, room.measure).into_iter())
        .map(|row| (None, Line::new(tone, format!("  {row}"))))
        .collect()
}

fn blank() -> Row {
    (None, Line::new(Tone::Plain, ""))
}

fn template(at: usize, template: &Template, cursor: Option<Item>, room: Room) -> Vec<Row> {
    let item = Item::Template(at);
    let focus = cursor == Some(item);
    let mut line = Line::new(Tone::Accent, if focus { "▸ " } else { "  " });
    let name = pad(&safe(&template.name), 10, room.measure);
    line.push(if focus { Tone::Strong } else { Tone::Plain }, &name);
    let count = format!("{:>3} steps    ", template.steps.len());
    line.push(Tone::Plain, &count);
    line.push(Tone::Dim, &safe(&template.description));
    let mut rows = vec![(Some(item), line)];
    if focus {
        let names: Vec<String> = template.steps.iter().map(|s| safe(s)).collect();
        let width = room.width.saturating_sub(14).max(10);
        rows.extend(
            (wrap(&names.join(", "), width, room.measure).into_iter())
                .map(|row| (None, Line::new(Tone::Dim, format!("              {row}")))),
        );
    }
    rows
}

/// `1 plan cannot be read`; none when all read.
pub(super) fn unread(files: &[String]) -> Option<String> {
    match files.len() {
        0 => None,
        1 => Some("1 plan cannot be read".to_owned()),
        many => Some(format!("{many} plans cannot be read")),
    }
}

/// The files that do not read, by name, and where the reason is said.
fn broken(files: &[String], room: Room) -> Vec<Row> {
    let Some(count) = unread(files) else {
        return Vec::new();
    };
    let names: Vec<String> = files.iter().map(|f| safe(f)).collect();
    let mut out = vec![blank()];
    out.extend(said(
        Tone::Bad,
        &format!("✗ {count}: {}", names.join(", ")),
        room,
    ));
    out.extend(said(Tone::Warn, "next: writfold kb lint", room));
    out
}

fn no_plan(
    (templates, files): (&[Template], &[String]),
    cursor: Option<Item>,
    room: Room,
) -> Vec<Row> {
    let mut owes =
        "This run has no plan: it owes every gate defined for the repository.".to_owned();
    if templates.is_empty() {
        if files.is_empty() {
            owes.push_str(" No plan is defined here.");
        }
        let mut out = said(Tone::Strong, &owes, room);
        out.extend(broken(files, room));
        return out;
    }
    let mut out = said(Tone::Strong, &owes, room);
    out.push(blank());
    out.extend(said(Tone::Dim, "Plans defined here", room));
    out.push(blank());
    for (at, one) in templates.iter().enumerate() {
        out.extend(template(at, one, cursor, room));
    }
    let chosen = match cursor {
        Some(Item::Template(at)) => templates.get(at),
        _ => None,
    };
    if let Some(chosen) = chosen {
        out.push(blank());
        let command = format!("writfold kb plan set {}", safe(&chosen.name));
        let mut line = Line::parts(&[(Tone::Warn, "  next: "), (Tone::Plain, &command)]);
        line.push(Tone::Dim, "   in a shell, or ask the agent for it");
        out.push((None, line));
    }
    out.extend(broken(files, room));
    out
}

pub(super) fn rows(shape: &Shape, cursor: Option<Item>, room: Room) -> Vec<Row> {
    match shape {
        Shape::NoRun => said(Tone::Strong, "This session has no run.", room),
        Shape::NoPlan {
            templates,
            unreadable,
        } => no_plan((templates, unreadable), cursor, room),
        Shape::Unreadable { why } => {
            let mut out = said(Tone::Bad, &format!("✗ {}", safe(why)), room);
            let never = "Nothing is drawn, because each order would be a guess.";
            out.extend(said(Tone::Dim, never, room));
            out.extend(said(Tone::Warn, "next: writfold kb plan status", room));
            out
        }
        Shape::Plan(_) => Vec::new(),
    }
}
