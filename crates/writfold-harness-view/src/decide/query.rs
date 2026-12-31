//! A question's tab (#549): the `ask` tool's options, one choice or
//! several, and Other where words may be typed. Nothing is cut: a long
//! option wraps under itself.
use super::{Box, Draft, draft::Row, draft::rows, facts::words, paint::Page, text::command_rows};
use crate::{line::Tone, scene::AskRow};
use writfold_harness::{id::AgentId, question::Question};

/// One row of a question: its mark, its label and what it says.
struct Choice<'a> {
    at: usize,
    mark: Option<bool>,
    label: &'a str,
    says: &'a str,
    /// The label's tone.
    tone: Tone,
}

fn choice(choice: &Choice<'_>, column: usize, on: bool, page: &mut Page) {
    let number = format!("[{}] ", choice.at.saturating_add(1));
    let (tone, mark) = match choice.mark {
        None => (Tone::Dim, ""),
        Some(true) => (Tone::Accent, "[x] "),
        Some(false) => (Tone::Dim, "[ ] "),
    };
    let says = if on { Tone::Plain } else { Tone::Dim };
    let name = choice.tone;
    // The marks of one row: nothing here saturates.
    let indent = number.len().saturating_add(mark.len()).saturating_add(2);
    let width = page.width(indent);
    let cells = page.cells(choice.label);
    let beside = width.saturating_sub(column.saturating_add(2));
    // The label in its column with its words beside it, when both fit a
    // useful width; else the words under the label.
    let stacked = cells > column || beside < 12;
    let mut labels = words(choice.label, width, page.room.measure).into_iter();
    let first = labels.next().unwrap_or_default();
    let mut told = words(
        choice.says,
        if stacked { width } else { beside },
        page.room.measure,
    )
    .into_iter();
    let (pad, lead) = if stacked {
        (String::new(), String::new())
    } else {
        let pad = " ".repeat(column.saturating_sub(cells).saturating_add(2));
        (pad, told.next().unwrap_or_default())
    };
    page.choice(
        choice.at,
        on,
        &[
            (Tone::Dim, &number),
            (tone, mark),
            (name, &first),
            (says, &pad),
            (says, &lead),
        ],
    );
    let under = " ".repeat(indent);
    for row in labels {
        page.row(&[(Tone::Strong, &under), (Tone::Strong, &row)]);
    }
    let under = if stacked {
        under
    } else {
        " ".repeat(indent.saturating_add(column).saturating_add(2))
    };
    for row in told.filter(|row| !row.is_empty()) {
        page.row(&[(says, &under), (says, &row)]);
    }
}

fn typed(draft: &Draft, question: &Question, at: usize, column: usize, page: &mut Page) {
    let on = draft.focus == at;
    let mark = (question.many).then(|| !draft.typed.trim().is_empty());
    let (label, says) = match question.claim {
        true => ("No, because", "type what is missing"),
        false => ("Other", "type an answer"),
    };
    if !on && draft.typed.is_empty() {
        let other = Choice {
            at,
            mark,
            label,
            says,
            tone: Tone::Strong,
        };
        choice(&other, column, on, page);
        return;
    }
    let width = page.width(column.saturating_add(12));
    let mut rows = command_rows(&draft.typed, width, page.room.measure);
    if on && let Some(last) = rows.last_mut() {
        last.push('█');
    }
    let mut rows = rows.into_iter();
    let other = Choice {
        at,
        mark,
        label,
        says: "",
        tone: Tone::Strong,
    };
    let number = format!("[{}] ", other.at.saturating_add(1));
    let pad = " ".repeat(column.saturating_sub(label.len()).saturating_add(2));
    let (mark_tone, box_mark) = match other.mark {
        None => (Tone::Dim, ""),
        Some(true) => (Tone::Accent, "[x] "),
        Some(false) => (Tone::Dim, "[ ] "),
    };
    let first = rows.next().unwrap_or_default();
    page.choice(
        at,
        on,
        &[
            (Tone::Dim, &number),
            (mark_tone, box_mark),
            (Tone::Strong, label),
            (Tone::Plain, &pad),
            (Tone::Plain, &first),
        ],
    );
    let under = " ".repeat(
        (number.len().saturating_add(box_mark.len()))
            .saturating_add(column)
            .saturating_add(4),
    );
    for row in rows {
        page.row(&[(Tone::Plain, &under), (Tone::Plain, &row)]);
    }
}

/// Who asks, what, and how many may be picked.
fn title(ask: &AskRow, question: &Question, name: &dyn Fn(AgentId) -> String, page: &mut Page) {
    let who = if ask.address.is_empty() {
        name(ask.agent)
    } else {
        ask.address.clone()
    };
    let tone = if ask.agent == AgentId::MAIN {
        Tone::Strong
    } else {
        Tone::Amber
    };
    let text = format!("{who} asks: {}", question.text);
    let width = page.width(0);
    for (index, row) in words(&text, width, page.room.measure)
        .into_iter()
        .enumerate()
    {
        match row.strip_prefix(&who).filter(|_| index == 0) {
            Some(rest) => page.row(&[(tone, &who), (Tone::Strong, rest)]),
            None => page.row(&[(Tone::Strong, &row)]),
        }
    }
    let pick = if question.many {
        "Pick any number."
    } else {
        "Pick one."
    };
    page.row(&[(Tone::Dim, pick)]);
}

/// What a claim's box says over its three rows: the goal as the operator
/// stated it, and the agent's reason, marked as the agent's words.
fn claimed(goal: Option<&str>, why: &str, page: &mut Page) {
    const NAME: usize = 11;
    page.row(&[(Tone::Strong, "Is the goal reached?")]);
    page.gap();
    let reason = format!("\"{why}\"");
    let said = [("GOAL", goal), ("WHY", Some(reason.as_str()))];
    for (name, said) in said
        .into_iter()
        .filter_map(|(name, said)| Some((name, said?)))
    {
        let width = page.width(NAME);
        for (at, row) in words(said, width, page.room.measure).iter().enumerate() {
            let head = if at == 0 { name } else { "" };
            let head = format!("{head:<NAME$}");
            page.row(&[(Tone::Dim, &head), (Tone::Plain, row)]);
        }
    }
    let under = " ".repeat(NAME);
    page.row(&[(Tone::Dim, &under), (Tone::Dim, "the agent’s words")]);
}

pub(super) fn lines(
    boxed: &Box,
    ask: &AskRow,
    question: &Question,
    name: &dyn Fn(AgentId) -> String,
    page: &mut Page,
) {
    let Some(draft) = boxed.draft() else {
        return;
    };
    if question.claim {
        claimed(boxed.goal.as_deref(), &question.text, page);
    } else if question.grant {
        for row in words(&question.text, page.width(0), page.room.measure) {
            page.row(&[(Tone::Strong, &row)]);
        }
    } else {
        title(ask, question, name, page);
    }
    page.divider();
    let longest = (question.options.iter())
        .map(|(label, _)| page.cells(label))
        .max();
    let column = longest
        .unwrap_or(0)
        .clamp(5, page.width(0).max(10).div_euclid(2));
    for (at, row) in rows(ask).into_iter().enumerate() {
        match row {
            Row::Option(index) => {
                let Some((label, says)) = question.options.get(index) else {
                    continue;
                };
                let option = Choice {
                    at,
                    mark: (question.many).then(|| draft.picked.contains(&index)),
                    label,
                    says,
                    tone: match question.grant {
                        true if index == 0 => Tone::Good,
                        true => Tone::Bad,
                        false => Tone::Strong,
                    },
                };
                choice(&option, column, draft.focus == at, page);
            }
            Row::Say => typed(draft, question, at, column, page),
            Row::Yes | Row::No | Row::Wider | Row::Folders | Row::KeepFolders => {}
        }
    }
}
