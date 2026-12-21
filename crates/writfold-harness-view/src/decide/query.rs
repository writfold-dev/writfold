//! A question's box (#549): the `ask` tool's options, one choice or
//! several, and a typed answer. Focus starts on the first row. Digits pick
//! a row (single choice: and confirm it; several: toggle it), Space toggles
//! the focused row, Enter confirms the focused row or the toggled rows,
//! Tab goes to the typed row, Esc dismisses. The same armed, one-box and
//! named-request rules as a permission's box apply: the box is the one
//! reducer.
use super::{Box, Key, Reply, Row};
use crate::{
    layout::{self, Room},
    line::{Fill, Line, Tone},
    scene::AskRow,
};
use writfold_harness::{
    event::Answer,
    question::{Choice, Question},
};

/// The rows of a question: its options, then the typed row if offered.
pub(super) fn rows(question: &Question) -> Vec<Row> {
    let mut rows: Vec<Row> = (0..question.options.len()).map(Row::Option).collect();
    if question.typed {
        rows.push(Row::Say);
    }
    rows
}

impl Box {
    fn chose(&self, choice: Choice) -> Reply {
        Reply {
            request: self.request,
            answer: Answer::Refuse,
            words: 0,
            said: None,
            choice: Some(choice),
            digest: String::new(),
        }
    }

    fn toggle(&mut self, index: usize) {
        match self.picked.binary_search(&index) {
            Ok(at) => {
                self.picked.remove(at);
            }
            Err(at) => self.picked.insert(at, index),
        }
    }

    /// Confirm the row at `at`: an option is chosen (or, for several, the
    /// toggled rows), the typed row gives its words if it has any.
    fn confirm(&mut self, question: &Question, at: usize) -> Option<Reply> {
        match *rows(question).get(at)? {
            Row::Option(index) => {
                let mut picks = if question.many && !self.picked.is_empty() {
                    self.picked.clone()
                } else {
                    vec![index]
                };
                picks.sort_unstable();
                let numbers = picks
                    .into_iter()
                    .map(|pick| pick.saturating_add(1))
                    .collect();
                Some(self.chose(Choice::Picks(numbers)))
            }
            Row::Once | Row::Session | Row::No | Row::Say => {
                let text = self.typed.trim();
                (!text.is_empty()).then(|| self.chose(Choice::Typed(text.to_owned())))
            }
        }
    }

    pub(super) fn ask_key(&mut self, key: Key, question: &Question) -> Option<Reply> {
        let rows = rows(question);
        let last = rows.len().saturating_sub(1);
        let typing = rows.get(self.focus) == Some(&Row::Say);
        match key {
            Key::Esc => return Some(self.chose(Choice::Dismissed)),
            Key::Up => self.focus = self.focus.saturating_sub(1),
            Key::Down => self.focus = self.focus.saturating_add(1).min(last),
            Key::Tab if question.typed => self.focus = last,
            Key::Char(letter) if typing => self.typed.push(letter),
            Key::Backspace if typing => {
                self.typed.pop();
            }
            Key::Char(' ') if question.many => {
                if let Some(Row::Option(index)) = rows.get(self.focus) {
                    self.toggle(*index);
                }
            }
            Key::Digit(n) => {
                let at = usize::from(n).checked_sub(1)?;
                match rows.get(at)? {
                    Row::Option(index) if question.many => {
                        self.focus = at;
                        self.toggle(*index);
                    }
                    Row::Option(_) => {
                        self.focus = at;
                        return self.confirm(question, at);
                    }
                    Row::Once | Row::Session | Row::No | Row::Say => self.focus = at,
                }
            }
            Key::Enter => return self.confirm(question, self.focus),
            Key::Click(at) => {
                if self.focus == at {
                    return self.confirm(question, at);
                }
                if at <= last {
                    self.focus = at;
                }
            }
            Key::Tab
            | Key::Char(_)
            | Key::Backspace
            | Key::Yes
            | Key::No
            | Key::Shorter
            | Key::Longer => {}
        }
        None
    }

    pub(super) fn ask_lines(
        &self,
        ask: &AskRow,
        question: &Question,
        who: &str,
        (at, of): (usize, usize),
        room: Room,
    ) -> Vec<Line> {
        let fit = |line| layout::fit_line(line, room);
        let mut head = Line::new(Tone::Faint, "╭─ ");
        head.push(Tone::Amber, who);
        head.push(Tone::Plain, " asks");
        head.push(Tone::Dim, &format!(" · {at} of {of}"));
        let mut out = vec![fit(head)];
        let ruled = |tone, text: &str| {
            let mut line = Line::new(Tone::Faint, "│ ");
            line.push(tone, text);
            fit(line)
        };
        let width = layout::text_width(room).saturating_sub(4).max(1);
        for text in super::command_rows(&question.text, width, room.measure) {
            out.push(ruled(Tone::Strong, &text));
        }
        for (position, row) in rows(question).into_iter().enumerate() {
            let on = self.focus == position;
            let mut line = Line::new(Tone::Faint, "│ ");
            line.push(Tone::Accent, if on { "❯ " } else { "  " });
            let number = position.saturating_add(1);
            match row {
                Row::Option(index) => {
                    let Some((label, says)) = question.options.get(index) else {
                        continue;
                    };
                    if question.many {
                        let mark = if self.picked.contains(&index) {
                            "[x] "
                        } else {
                            "[ ] "
                        };
                        line.push(Tone::Dim, mark);
                    }
                    line.push(Tone::Plain, &format!("{number}. {label}"));
                    line.push(Tone::Dim, &format!(" · {says}"));
                }
                Row::Once | Row::Session | Row::No | Row::Say => {
                    let shown = if on || !self.typed.is_empty() {
                        format!("{number}. type an answer: {}_", self.typed)
                    } else {
                        format!("{number}. type an answer")
                    };
                    line.push(Tone::Plain, &shown);
                }
            }
            out.push(fit(if on { line.filled(Fill::Focus) } else { line }));
        }
        let _ = ask;
        out.push(fit(Line::new(Tone::Faint, "╰─")));
        out
    }
}
