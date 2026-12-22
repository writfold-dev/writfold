//! A permission's tab: who asks, the whole command, what it reaches, why,
//! then Yes, No, Other, and apart from them what is wider than this call.
use super::{
    Box, Draft, WINDOW,
    draft::{Row, wider},
    facts,
    paint::Page,
    text::{self, CommandRow},
};
use crate::{
    layout::Room,
    line::{Fill, Line, Tone},
    scene::AskRow,
};
use writfold_harness::id::AgentId;

/// The cells a command keeps for `$ ` or its mark.
const LEAD: usize = 2;

/// What the box says is asked.
fn question_of_kind(ask: &AskRow) -> String {
    if ask.detail.owed.is_some() {
        return format!(
            "wants to {}: this step is owed and was refused twice",
            ask.tool
        );
    }
    let what = match ask.detail.rung.as_str() {
        "the network" => "wants to run a command with the network",
        "folders" => "wants to run a command that reaches folders beyond the work tree",
        rung if rung.starts_with("publishing") => "wants to publish",
        "no sandbox" => "wants to run a command outside the sandbox",
        "a web page" => "wants to read a web page",
        "delivery" => "wants to check a candidate for delivery",
        _ => "wants to change the work tree",
    };
    what.to_owned()
}

/// The command's rows in this room.
fn rows(ask: &AskRow, room: Room) -> Vec<CommandRow> {
    let width = Page::new(room).width(LEAD);
    text::asked_rows(ask, width, room.measure)
}

/// How many rows the command takes in this room.
pub(super) fn total_rows(ask: &AskRow, room: Room) -> usize {
    rows(ask, room).len()
}

fn title(ask: &AskRow, who: &str, main: bool, page: &mut Page) {
    let tone = if main { Tone::Strong } else { Tone::Amber };
    let text = format!("{who} {}", question_of_kind(ask));
    let width = page.width(0);
    for (index, row) in facts::words(&text, width, page.room.measure)
        .into_iter()
        .enumerate()
    {
        match row.strip_prefix(who).filter(|_| index == 0) {
            Some(rest) => page.row(&[(tone, who), (Tone::Strong, rest)]),
            None => page.row(&[(Tone::Strong, &row)]),
        }
    }
}

fn command(draft: &Draft, ask: &AskRow, page: &mut Page) {
    let all = rows(ask, page.room);
    let shell = ask.detail.change.is_empty();
    let shown = all.iter().enumerate().skip(draft.scroll).take(WINDOW);
    for (index, row) in shown {
        let (tone, lead) = match row {
            _ if row.wrapped => (Tone::Faint, "┆ "),
            _ if shell && index == 0 => (Tone::Dim, "$ "),
            _ => (Tone::Faint, "  "),
        };
        let mut line = Line::new(Tone::Faint, "│  ");
        line.push(tone, lead);
        line.push(Tone::Strong, &row.text);
        if row.fill != Fill::None {
            line = line.filled(row.fill);
        }
        page.push(line);
    }
    if all.len() > WINDOW {
        let end = draft.scroll.saturating_add(WINDOW).min(all.len());
        let from = draft.scroll.saturating_add(1);
        let more = if draft.seen_end {
            format!("  rows {from}-{end} of {}", all.len())
        } else {
            format!(
                "  rows {from}-{end} of {}: ↓ shows the rest before you can allow it",
                all.len()
            )
        };
        for row in facts::words(more.trim_start(), page.width(2), page.room.measure) {
            page.row(&[(Tone::Dim, "  "), (Tone::Dim, &row)]);
        }
    }
}

/// `number  Label   ` as parts of a choice row.
fn numbered(at: usize, label: &str) -> (String, String) {
    (format!("{}  ", at.saturating_add(1)), format!("{label:<8}"))
}

/// The typed words of Other, wrapped under their column.
fn other(draft: &Draft, on: bool, page: &mut Page) {
    let (number, label) = numbered(2, "Other");
    if !on && draft.typed.is_empty() {
        let head = [(Tone::Dim, number.as_str()), (Tone::Strong, label.as_str())];
        let says = "do not run it, and say what to do instead";
        page.choice_text(2, on, &head, (Tone::Dim, says));
        return;
    }
    let width = page.width(14);
    let mut typed = text::command_rows(&draft.typed, width, page.room.measure);
    if on && let Some(last) = typed.last_mut() {
        last.push('█');
    }
    for (index, row) in typed.iter().enumerate() {
        if index == 0 {
            page.choice(
                2,
                on,
                &[
                    (Tone::Dim, &number),
                    (Tone::Strong, &label),
                    (Tone::Plain, row),
                ],
            );
        } else {
            page.row(&[(Tone::Plain, "             "), (Tone::Plain, row)]);
        }
    }
    let said = "the call does not run; the agent gets these words";
    for row in facts::words(said, page.width(13), page.room.measure) {
        page.row(&[(Tone::Dim, "             "), (Tone::Dim, &row)]);
    }
}

fn choices(draft: &Draft, ask: &AskRow, page: &mut Page) {
    let focused = draft.row(ask);
    let (number, label) = numbered(0, "Yes");
    let can = if draft.seen_end {
        Tone::Good
    } else {
        Tone::Dim
    };
    let yes = [(Tone::Dim, number.as_str()), (can, label.as_str())];
    let on = focused == Some(Row::Yes);
    let (once, grant) = (
        "run this call, ",
        "and grant the 1 ticked below until the session ends",
    );
    let both = page.cells(once) + page.cells(grant);
    if !draft.ticked {
        page.choice_text(0, on, &yes, (Tone::Dim, "run this call, once"));
    } else if both <= page.width(2 + page.cells(&number) + page.cells(&label)) {
        let [a, b] = yes;
        page.choice(0, on, &[a, b, (Tone::Dim, once), (Tone::Warn, grant)]);
    } else {
        page.choice_text(0, on, &yes, (Tone::Warn, &format!("{once}{grant}")));
    }
    let (number, label) = numbered(1, "No");
    let on = focused == Some(Row::No);
    let says = if on { Tone::Plain } else { Tone::Dim };
    let no = [(Tone::Dim, number.as_str()), (Tone::Bad, label.as_str())];
    page.choice_text(1, on, &no, (says, "do not run it"));
    other(draft, focused == Some(Row::Say), page);
    if !wider(ask) {
        return;
    }
    page.gap();
    heading(page);
    let (tone, mark) = if draft.ticked {
        (Tone::Accent, "[x] ")
    } else {
        (Tone::Dim, "[ ] ")
    };
    let covers = format!("starts with `{}`, with the same reach", draft.prefix(ask));
    let on = focused == Some(Row::Wider);
    let says = if on { Tone::Plain } else { Tone::Dim };
    let head = [
        (Tone::Dim, "4  "),
        (tone, mark),
        (Tone::Strong, "This command  "),
    ];
    page.choice_text(3, on, &head, (says, &covers));
}

/// What sets the wider grants apart from Yes, No and Other.
fn heading(page: &mut Page) {
    let (title, until) = (
        "Wider than this call",
        "until the session ends · sent only with Yes",
    );
    let whole = format!("{title} · {until}");
    if page.cells(&whole) <= page.width(0) {
        page.row(&[(Tone::Warn, title), (Tone::Dim, " · "), (Tone::Dim, until)]);
        return;
    }
    page.row(&[(Tone::Warn, title)]);
    for row in facts::words(until, page.width(0), page.room.measure) {
        page.row(&[(Tone::Dim, &row)]);
    }
}

pub(super) fn lines(boxed: &Box, ask: &AskRow, name: &dyn Fn(AgentId) -> String, page: &mut Page) {
    let Some(draft) = boxed.draft() else {
        return;
    };
    let room = page.room;
    title(ask, &name(ask.agent), ask.agent == AgentId::MAIN, page);
    page.gap();
    command(draft, ask, page);
    page.gap();
    for line in facts::lines(ask, room) {
        page.push(line);
    }
    page.gap();
    choices(draft, ask, page);
}
