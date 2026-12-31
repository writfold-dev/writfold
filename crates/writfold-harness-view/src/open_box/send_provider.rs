//! Consent box shown before `/model` switches to a provider not yet allowed
//! for this project (#1124). Starts on `No`; stray typing never answers.
use crate::cells::{Room, fit_line, wrap};
use crate::{
    decide::{Key, Painted},
    keyboard,
    line::{Fill, Line, Tone},
};

/// Where the box starts: No.
const NO: usize = 2;

/// Answer to the mid-session provider switch consent box (#1124).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SendProviderAnswer {
    /// Allow for this session only.
    Session,
    /// Allow for this project (`[[hold]] in = "<tree>"` `send:<provider>`).
    Project,
    /// Do not switch; send nothing.
    No,
}

const SEND_ANSWERS: [(SendProviderAnswer, &str); 3] = [
    (SendProviderAnswer::Session, "Yes, for this session"),
    (SendProviderAnswer::Project, "Yes, for this project"),
    (SendProviderAnswer::No, "No"),
];

/// Consent box shown before `/model` switches to a provider not yet allowed
/// for this project (#1124). Starts on `No`; stray typing never answers.
#[derive(Clone, Debug, Default)]
pub struct SendProviderBox {
    pub provider_name: String,
    pub model: String,
    focus: Option<usize>,
    typing: bool,
}

impl SendProviderBox {
    pub fn new(provider_name: String, model: String) -> Self {
        SendProviderBox {
            provider_name,
            model,
            focus: None,
            typing: false,
        }
    }

    fn at(&self) -> usize {
        self.focus.unwrap_or(NO)
    }

    fn on(&mut self, at: usize) {
        if at < SEND_ANSWERS.len() {
            self.focus = Some(at);
        }
    }

    fn chosen(&self) -> Option<SendProviderAnswer> {
        SEND_ANSWERS.get(self.at()).map(|(answer, _)| *answer)
    }

    pub fn key(&mut self, key: &Key) -> Option<SendProviderAnswer> {
        match key {
            Key::Esc => return Some(SendProviderAnswer::No),
            Key::Up => {
                self.typing = false;
                self.on(self.at().saturating_sub(1));
            }
            Key::Down => {
                self.typing = false;
                self.on(self.at().saturating_add(1));
            }
            Key::Click(at) => {
                self.typing = false;
                if *at == self.at() {
                    return self.chosen();
                }
                self.on(*at);
            }
            Key::Enter if !self.typing => return self.chosen(),
            Key::Digit(n) if !self.typing => self.on(usize::from(*n).wrapping_sub(1)),
            Key::Char(_) | Key::Backspace => {
                self.typing = true;
                self.focus = Some(NO);
            }
            Key::Enter
            | Key::Digit(_)
            | Key::Yes
            | Key::No
            | Key::Left
            | Key::Right
            | Key::Next
            | Key::Prev
            | Key::Other
            | Key::Shorter
            | Key::Longer
            | Key::PageUp
            | Key::PageDown
            | Key::Wheel(_) => {}
        }
        None
    }

    pub fn paint(&self, room: Room, holds: bool) -> Painted {
        let mut out = Painted::default();
        let width = room.width.saturating_sub(3).max(1);
        let push = |out: &mut Painted, line: Line| out.lines.push(fit_line(line, room));
        push(
            &mut out,
            Line::parts(&[
                (Tone::Faint, "┌─ "),
                (
                    Tone::Strong,
                    &format!("Send this session to {}?", self.provider_name),
                ),
            ]),
        );
        let body = format!(
            "{} gets the conversation so far (messages, tool calls and results) and what the agent reads from now on. Model: {}.",
            self.provider_name, self.model
        );
        for row in wrap(&body, width, room.measure) {
            let mut line = Line::new(Tone::Faint, "│  ");
            line.push(Tone::Plain, &row);
            push(&mut out, line);
        }
        self.paint_answers(&mut out, room, holds);
        out
    }

    fn paint_answers(&self, out: &mut Painted, room: Room, holds: bool) {
        let push = |out: &mut Painted, line: Line| out.lines.push(fit_line(line, room));
        push(
            out,
            Line::new(
                Tone::Faint,
                format!("├{}", "─".repeat(room.width.saturating_sub(1))),
            ),
        );
        for (at, (_, label)) in SEND_ANSWERS.iter().enumerate() {
            let focused = at == self.at();
            let mut line = Line::new(Tone::Faint, "│  ");
            line.push(Tone::Accent, if focused { "▸ " } else { "  " });
            line.push(Tone::Dim, &format!("[{}] ", at.saturating_add(1)));
            line.push(Tone::Strong, label);
            out.hits.push((out.lines.len(), at));
            push(
                out,
                if focused {
                    line.filled(Fill::Focus)
                } else {
                    line
                },
            );
        }
        if !holds {
            return push(out, keyboard::row(room));
        }
        let foot = if self.typing {
            Line::parts(&[
                (Tone::Faint, "└─ "),
                (
                    Tone::Dim,
                    "typing does not answer: ↑ or ↓ first · ESC says no",
                ),
            ])
        } else {
            Line::parts(&[
                (Tone::Faint, "└─ "),
                (Tone::Plain, "ESC"),
                (Tone::Dim, " says no   "),
                (Tone::Plain, "ENTER"),
                (Tone::Dim, " answers   "),
                (Tone::Plain, "↑↓"),
                (Tone::Dim, " choose"),
            ])
        };
        push(out, foot);
    }
}
