//! The box's first row: a filled tab for each request and, for answers that
//! are kept, Review; then how many there are.
use super::{Box, Draft, Tab};
use crate::cells::{Room, cells};
use crate::{
    line::{Line, Tone},
    scene::AskRow,
};
use writfold_harness::{event::Answer, id::AgentId, question::Choice};

struct Chip {
    sign: &'static str,
    name: String,
    /// What it asks for; empty for Review.
    kind: String,
    tone: Tone,
    open: bool,
}

/// The uppercase Swiss micro-label for what a request asks.
pub(super) fn kind(ask: &AskRow) -> &'static str {
    match &ask.question {
        Some(question) if question.grant => return "FOLDER",
        Some(question) if question.claim => return "GOAL",
        Some(_) => return "QUESTION",
        None => {}
    }
    if ask.detail.owed.is_some() {
        return "OWED";
    }
    let rung = ask.detail.rung.as_str();
    [
        ("publish", "PUBLISH"),
        ("a commit", "COMMIT"),
        ("no sandbox", "OUTSIDE"),
        ("network", "NETWORK"),
        ("folders", "FOLDERS"),
        ("web", "WEB"),
        ("delivery", "DELIVERY"),
    ]
    .into_iter()
    .find(|(word, _)| rung.contains(word))
    .map_or("CHANGE", |(_, kind)| kind)
}

/// Whether this request carries elevated blast radius (sandbox escape or
/// publishing), painted in `TabDanger` with a crimson upper-left rail.
pub(super) fn danger(ask: &AskRow) -> bool {
    matches!(kind(ask), "OUTSIDE" | "PUBLISH")
}

/// Whether a kept answer lets something happen: a yes, or an answer.
pub(super) fn allows(draft: &Draft) -> Option<bool> {
    let reply = draft.kept.as_ref()?;
    Some(match &reply.choice {
        Some(choice) => *choice != Choice::Dismissed,
        None => reply.answer != Answer::Refuse,
    })
}

fn chip(draft: &Draft, ask: &AskRow, open: bool, name: String) -> Chip {
    let (sign, kept) = match allows(draft) {
        Some(true) => ("✓", Some(Tone::TabYes)),
        Some(false) => ("✗", Some(Tone::TabNo)),
        None if ask.question.is_some() => ("?", None),
        None => ("!", None),
    };
    let new = if draft.new && !open { " · NEW" } else { "" };
    let open_tone = if danger(ask) {
        Tone::TabDanger
    } else {
        Tone::TabOpen
    };
    Chip {
        sign,
        name,
        kind: format!("{}{new}", kind(ask)),
        tone: if open {
            open_tone
        } else {
            kept.unwrap_or(Tone::TabWait)
        },
        open,
    }
}

impl Chip {
    /// The label and its two cells of padding on each side.
    fn text(&self, short: bool, bare: bool) -> String {
        let (left, right) = if bare && self.open {
            ("[ ", " ]")
        } else {
            ("  ", "  ")
        };
        let label = if self.sign.is_empty() {
            self.name.clone()
        } else if short && !self.open {
            format!("{} {}", self.sign, self.name)
        } else {
            format!("{} {} · {}", self.sign, self.name, self.kind)
        };
        format!("{left}{label}{right}")
    }
}

fn chips(boxed: &Box, asks: &[AskRow], name: &dyn Fn(AgentId) -> String) -> Vec<Chip> {
    let mut out: Vec<Chip> = (boxed.drafts.iter())
        .filter_map(|draft| {
            let ask = asks.iter().find(|ask| ask.request == draft.request)?;
            let open = boxed.open == Tab::Request(draft.request);
            Some(chip(draft, ask, open, name(ask.agent)))
        })
        .collect();
    if boxed.keeping {
        let open = boxed.open == Tab::Review;
        out.push(Chip {
            sign: "",
            name: "REVIEW".to_owned(),
            kind: String::new(),
            tone: if open { Tone::TabOpen } else { Tone::TabWait },
            open,
        });
    }
    out
}

/// The tabs `shown` (first and last), with a count for those left out.
fn laid(chips: &[Chip], shown: (usize, usize), short: bool, bare: bool) -> Vec<(Tone, String)> {
    let mut out = Vec::new();
    let hidden = |n: usize| (n > 0).then(|| (Tone::Dim, format!("+{n}")));
    out.extend(hidden(shown.0));
    let visible = chips.iter().enumerate();
    for (_, chip) in visible.filter(|(at, _)| (shown.0..=shown.1).contains(at)) {
        out.push((chip.tone, chip.text(short, bare)));
    }
    out.extend(hidden(
        chips.len().saturating_sub(shown.1.saturating_add(1)),
    ));
    out
}

fn width(parts: &[(Tone, String)], room: Room) -> usize {
    let spaces = parts.len().saturating_sub(1);
    (parts
        .iter()
        .map(|(_, text)| cells(text, room.measure))
        .sum::<usize>())
    .saturating_add(spaces)
}

/// The tabs that fit `most` cells: whole; then the closed ones without
/// their kind; then those far from the open one as a count.
fn fitted(chips: &[Chip], most: usize, bare: bool, room: Room) -> Vec<(Tone, String)> {
    let all = (0, chips.len().saturating_sub(1));
    for short in [false, true] {
        let parts = laid(chips, all, short, bare);
        if width(&parts, room) <= most {
            return parts;
        }
    }
    let open = chips.iter().position(|chip| chip.open).unwrap_or(0);
    let (mut first, mut last) = all;
    while first < last {
        if open.saturating_sub(first) > last.saturating_sub(open) {
            first = first.saturating_add(1);
        } else {
            last = last.saturating_sub(1);
        }
        let parts = laid(chips, (first, last), true, bare);
        if width(&parts, room) <= most {
            return parts;
        }
    }
    laid(chips, (open, open), true, bare)
}

fn counted(boxed: &Box) -> String {
    let all = boxed.drafts.len();
    let answered = boxed.drafts.iter().filter(|d| d.kept.is_some()).count();
    match all {
        _ if boxed.keeping && answered > 0 => format!("{answered}/{all} ANSWERED"),
        1 => "1 REQUEST".to_owned(),
        _ => format!("{all} REQUESTS"),
    }
}

/// The first row: `┌─ ` (crimson when the open request is outside/publish),
/// the tabs, and the count at the right where it fits.
pub(super) fn row(
    boxed: &Box,
    asks: &[AskRow],
    name: &dyn Fn(AgentId) -> String,
    room: Room,
) -> Line {
    let corner = if boxed.asked(asks).is_some_and(danger) {
        Tone::Bad
    } else {
        Tone::Faint
    };
    let mut line = Line::new(corner, "┌─ ");
    let most = room.width.saturating_sub(cells(&line.text, room.measure));
    let parts = fitted(&chips(boxed, asks, name), most, boxed.bare, room);
    for (index, (tone, text)) in parts.iter().enumerate() {
        if index > 0 {
            line.push(Tone::Plain, " ");
        }
        line.push(*tone, text);
    }
    let count = counted(boxed);
    let used = cells(&line.text, room.measure).saturating_add(cells(&count, room.measure));
    if let Some(space) = room.width.checked_sub(used).filter(|space| *space >= 2) {
        line.push(Tone::Plain, &" ".repeat(space));
        line.push(Tone::Dim, &count);
    }
    line
}
