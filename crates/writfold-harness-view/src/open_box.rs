//! The box that says what open means (#1298), shown when the operator asks
//! for it and has not allowed it yet. It starts on No, and no letter or
//! digit answers by itself.
use crate::cells::{Room, fit_line, wrap};
use crate::{
    decide::{Key, Painted},
    keyboard,
    line::{Fill, Line, Tone},
    scene::mode::{open_head, open_means},
};

/// What the operator answered.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Opened {
    /// Open now, and in Shift+Tab for the rest of this session.
    Session,
    /// Open now, and in Shift+Tab from now on.
    Keep,
    No,
}

const ANSWERS: [(Opened, &str); 3] = [
    (Opened::Session, "Yes, for this session"),
    (Opened::Keep, "Yes, and keep it in Shift+Tab from now on"),
    (Opened::No, "No"),
];
/// Where the box starts: No.
const NO: usize = 2;

/// The box and its focused answer.
#[derive(Clone, Copy, Debug, Default)]
pub struct OpenBox {
    focus: Option<usize>,
    /// Something was typed that is no answer: a prompt, maybe, so Enter does
    /// not answer until an arrow says the box is meant.
    typing: bool,
    /// Commands would stay in the sandbox: the box says so.
    kept: bool,
}

impl OpenBox {
    /// The box as the engine's word on open has it.
    pub fn new(kept: bool) -> Self {
        OpenBox {
            kept,
            ..OpenBox::default()
        }
    }

    fn at(&self) -> usize {
        self.focus.unwrap_or(NO)
    }

    fn on(&mut self, at: usize) {
        if at < ANSWERS.len() {
            self.focus = Some(at);
        }
    }

    fn chosen(&self) -> Option<Opened> {
        ANSWERS.get(self.at()).map(|(answer, _)| *answer)
    }

    /// Take one key.
    pub fn key(&mut self, key: &Key) -> Option<Opened> {
        match key {
            Key::Esc => return Some(Opened::No),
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

    /// The box in `room`.
    /// `holds`: it has the keyboard.
    pub fn paint(&self, room: Room, holds: bool) -> Painted {
        let mut out = Painted::default();
        let width = room.width.saturating_sub(3).max(1);
        let push = |out: &mut Painted, line: Line| out.lines.push(fit_line(line, room));
        push(
            &mut out,
            Line::parts(&[
                (Tone::Faint, "┌─ "),
                (Tone::ModeOpen, " OPEN "),
                (Tone::Strong, &format!("  {}", open_head(self.kept))),
            ]),
        );
        for row in wrap(open_means(self.kept), width, room.measure) {
            let mut line = Line::new(Tone::Faint, "│  ");
            line.push(Tone::Plain, &row);
            push(&mut out, line);
        }
        push(
            &mut out,
            Line::new(
                Tone::Faint,
                format!("├{}", "─".repeat(room.width.saturating_sub(1))),
            ),
        );
        for (at, (_, label)) in ANSWERS.iter().enumerate() {
            let focused = at == self.at();
            let mut line = Line::new(Tone::Faint, "│  ");
            line.push(Tone::Accent, if focused { "▸ " } else { "  " });
            line.push(Tone::Dim, &format!("[{}] ", at.saturating_add(1)));
            line.push(Tone::Strong, label);
            out.hits.push((out.lines.len(), at));
            push(
                &mut out,
                if focused {
                    line.filled(Fill::Focus)
                } else {
                    line
                },
            );
        }
        if !holds {
            push(&mut out, keyboard::row(room));
            return out;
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
        push(&mut out, foot);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_starts_on_no_and_no_typed_letter_answers() {
        let mut open = OpenBox::default();
        assert_eq!(open.key(&Key::Enter), Some(Opened::No));
        for key in [Key::Char('y'), Key::Digit(1), Key::Enter] {
            assert_eq!(open.key(&key), None);
        }
        assert_eq!(open.key(&Key::Up), None);
        assert_eq!(open.key(&Key::Enter), Some(Opened::Keep));
        assert_eq!(open.key(&Key::Up), None);
        assert_eq!(open.key(&Key::Enter), Some(Opened::Session));
        assert_eq!(open.key(&Key::Esc), Some(Opened::No));
    }
}
