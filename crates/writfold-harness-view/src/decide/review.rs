//! The Review tab: every request with the decision, the agent, the whole
//! command or question, how wide the answer is and the typed words. Submit
//! sends the kept answers; a request with none stays in the queue.
use super::{Box, Draft, Reply, draft::grant, paint::Page, tabs::allows, text};
use crate::cells::Room;
use crate::{
    line::{Line, Tone},
    scene::AskRow,
};
use writfold_harness::{event::Answer, id::AgentId, question::Choice};

/// The cells of the decision and of the agent's name.
const DECISION: usize = 9;
const WHO: usize = 10;

/// What a question's answer was, in words.
fn answered(ask: &AskRow, choice: &Choice) -> String {
    match choice {
        Choice::Dismissed => "dismissed".to_owned(),
        Choice::Typed(words) => format!("you wrote: {words}"),
        Choice::Picks(picks) => (picks.iter())
            .filter_map(|pick| {
                let options = &ask.question.as_ref()?.options;
                options.get(pick.checked_sub(1)?).map(|(label, _)| &**label)
            })
            .collect::<Vec<_>>()
            .join(" · "),
    }
}

/// The rows under an entry's subject: how wide the answer is.
fn width_of(draft: &Draft, ask: &AskRow, reply: Option<&Reply>) -> Vec<(Tone, String)> {
    let Some(reply) = reply else {
        return vec![(Tone::Dim, "still waiting".to_owned())];
    };
    if let Some(choice) = &reply.choice {
        return vec![(Tone::Dim, answered(ask, choice))];
    }
    let mut wider = Vec::new();
    let branch = ask.detail.commit.as_ref().and_then(|c| c.branch.as_ref());
    if reply.answer == Answer::Session && ask.detail.network {
        wider.push(
            "and wider: the network, for every contained command until the session ends".to_owned(),
        );
    } else if reply.answer == Answer::Session
        && let Some(branch) = branch
    {
        wider.push(format!(
            "and wider: commits on {branch} until the session ends"
        ));
    } else if reply.answer == Answer::Session
        && let Some(site) = ask.site()
    {
        wider.push(format!(
            "and wider: any page of {site} until the session ends"
        ));
        if reply.folders {
            wider.push(format!("and kept: {site} in your harness.toml"));
        }
    } else if reply.answer == Answer::Session && ask.detail.exact {
        wider.push("and wider: this exact command line until the session ends, with no box, guarded acts too".to_owned());
    } else if reply.answer == Answer::Session {
        wider.push(format!(
            "and wider: commands that start with `{}` until the session ends",
            draft.prefix(ask)
        ));
    }
    if reply.folders
        && let Some(model) = ask.model()
    {
        wider.push(format!("and kept: {model} in your harness.toml"));
    }
    if reply.folders && !ask.detail.work.is_empty() {
        let paths = ask.detail.work.join(" ");
        wider.push(format!(
            "and wider: {paths} a work folder until the session ends"
        ));
    }
    if reply.folders && !ask.detail.offered.is_empty() {
        let paths = ask.detail.offered.join(" ");
        wider.push(format!(
            "and wider: {paths} shown read-only until the session ends"
        ));
    }
    match reply.answer {
        Answer::Once | Answer::Session if wider.is_empty() => {
            vec![(Tone::Dim, "this call, once".to_owned())]
        }
        Answer::Once | Answer::Session => {
            let rows = wider.into_iter().map(|row| (Tone::Warn, row));
            std::iter::once((Tone::Dim, "this call".to_owned()))
                .chain(rows)
                .collect()
        }
        Answer::Refuse => {
            let said = (reply.said.as_ref())
                .map_or_else(String::new, |words| format!(" · you said: {words}"));
            vec![(Tone::Dim, format!("does not run{said}"))]
        }
    }
}

/// One request: its decision, agent and whole subject, then how wide.
fn entry(draft: &Draft, ask: &AskRow, who: &str, room: Room, out: &mut Vec<Line>) {
    let (tone, decision) = match (allows(draft), ask.question.is_some()) {
        (Some(true), false) => (Tone::Good, "✓ Yes"),
        (Some(false), false) => (Tone::Bad, "✗ No"),
        (Some(true), true) if grant(ask) => (Tone::Good, "✓ Yes"),
        (Some(false), true) if grant(ask) => (Tone::Bad, "✗ No"),
        (Some(true), true) => (Tone::Good, "✓ Answer"),
        (Some(false), true) => (Tone::Bad, "✗ None"),
        (None, _) => (Tone::Dim, "  Waiting"),
    };
    let width = Page::new(room).width(DECISION + WHO + 2);
    let mut subject: Vec<(Tone, &str, String)> = Vec::new();
    match &ask.question {
        Some(question) => {
            let rows = super::facts::words(&question.text, width, room.measure);
            subject.extend(rows.into_iter().map(|row| (Tone::Plain, "", row)));
        }
        None => {
            let rows = text::asked_rows(ask, width, room.measure);
            for (index, row) in rows.into_iter().enumerate() {
                let lead = match () {
                    () if row.wrapped => "┆ ",
                    () if index == 0 && ask.detail.change.is_empty() && !ask.names_a_file() => "$ ",
                    () => "  ",
                };
                subject.push((Tone::Plain, lead, row.text));
            }
        }
    }
    let indent = " ".repeat(DECISION + WHO);
    let who: String = who.chars().take(WHO - 1).collect();
    let who_tone = if ask.agent == AgentId::MAIN {
        Tone::Strong
    } else {
        Tone::Amber
    };
    for (index, (tone_of, lead, row)) in subject.into_iter().enumerate() {
        let mut line = Line::new(Tone::Faint, "│  ");
        if index == 0 {
            line.push(tone, &format!("{decision:<DECISION$}"));
            line.push(who_tone, &format!("{who:<WHO$}"));
        } else {
            line.push(Tone::Plain, &indent);
        }
        line.push(Tone::Faint, lead);
        line.push(tone_of, &row);
        out.push(line);
    }
    for (tone, text) in width_of(draft, ask, draft.kept.as_ref()) {
        for row in super::facts::words(&text, width, room.measure) {
            let mut line = Line::new(Tone::Faint, "│  ");
            line.push(tone, &indent);
            line.push(tone, &row);
            out.push(line);
        }
    }
}

/// Every entry, as rows.
pub(super) fn body(
    boxed: &Box,
    asks: &[AskRow],
    name: &dyn Fn(AgentId) -> String,
    room: Room,
) -> Vec<Line> {
    let mut out = Vec::new();
    for draft in &boxed.drafts {
        let Some(ask) = asks.iter().find(|ask| ask.request == draft.request) else {
            continue;
        };
        if !out.is_empty() {
            out.push(Line::new(Tone::Faint, "│"));
        }
        let start = out.len();
        entry(draft, ask, &name(ask.agent), room, &mut out);
        ask.colour.apply(out.get_mut(start..).unwrap_or_default());
    }
    out
}

pub(super) fn lines(
    boxed: &Box,
    asks: &[AskRow],
    name: &dyn Fn(AgentId) -> String,
    page: &mut Page,
) {
    let ready = boxed.drafts.iter().filter(|d| d.kept.is_some()).count();
    let head = match ready {
        0 => "No answer is ready yet.".to_owned(),
        1 => "1 answer is ready. Nothing has been sent.".to_owned(),
        n => format!("{n} answers are ready. Nothing has been sent."),
    };
    for row in super::facts::words(&head, page.width(0), page.room.measure) {
        page.row(&[(Tone::Strong, &row)]);
    }
    page.gap();
    let body = body(boxed, asks, name, page.room);
    let total = body.len();
    let window = boxed.review_window(total);
    let from = boxed.review_at();
    for line in body.into_iter().skip(from).take(window) {
        page.push(line);
    }
    if total > window {
        let end = from.saturating_add(window).min(total);
        let rest = if boxed.review_read() {
            ""
        } else {
            ": PgDn shows the rest before you can submit"
        };
        let more = format!("rows {}-{end} of {total}{rest}", from.saturating_add(1));
        for row in super::facts::words(&more, page.width(0), page.room.measure) {
            page.row(&[(Tone::Dim, &row)]);
        }
    }
    page.divider();
    let send = match ready {
        1 => "send this answer".to_owned(),
        n => format!("send these {n} answers"),
    };
    for (at, label, says) in [
        (0, "SUBMIT", send.as_str()),
        (1, "KEEP EDITING", "back to the first request"),
    ] {
        let on = boxed.review_focus == at;
        let number = format!("[{}] ", at.saturating_add(1));
        let label = format!("{label:<14}");
        let head = [(Tone::Dim, number.as_str()), (Tone::Strong, label.as_str())];
        let tone = if on { Tone::Plain } else { Tone::Dim };
        page.choice_text(at, on, &head, (tone, says));
    }
}
