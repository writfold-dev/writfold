//! The box that says what open means (#1298), shown when the operator asks
//! for it and has not allowed it yet. It starts on No, and no letter or
//! digit answers by itself.
use crate::{
    decide::{Key, Painted},
    layout::{self, Room},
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

    /// The prompt got text while the box stood, or held some when it
    /// opened: Enter does not take the default (#1608).
    pub fn stray(&mut self) {
        (self.typing, self.focus) = (true, Some(NO));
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
            | Key::Back
            | Key::PageUp
            | Key::PageDown
            | Key::Wheel(_) => {}
        }
        None
    }

    /// The box in `room`.
    pub fn paint(&self, room: Room) -> Painted {
        let mut out = Painted::default();
        let width = room.width.saturating_sub(3).max(1);
        let push = |out: &mut Painted, line: Line| out.lines.push(layout::fit_line(line, room));
        let mut head = Line::new(Tone::Warn, "● ");
        head.push(Tone::Strong, &format!("Open: {}", open_head(self.kept)));
        push(&mut out, head);
        for row in layout::wrap(open_means(self.kept), width, room.measure) {
            let mut line = Line::new(Tone::Faint, "│  ");
            line.push(Tone::Plain, &row);
            push(&mut out, line);
        }
        push(&mut out, Line::new(Tone::Faint, "│"));
        for (at, (_, label)) in ANSWERS.iter().enumerate() {
            let focused = at == self.at();
            let mut line = Line::new(Tone::Faint, "│  ");
            line.push(Tone::Accent, if focused { "❯ " } else { "  " });
            line.push(Tone::Strong, &format!("{}. {label}", at.saturating_add(1)));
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
        push(&mut out, Line::new(Tone::Faint, "╰─"));
        let hint = match self.typing {
            true => "typing does not answer: ↑ or ↓ first · esc says no",
            false => "↑↓ choose · enter answers · esc says no",
        };
        for row in layout::wrap(hint, width, room.measure) {
            push(&mut out, Line::new(Tone::Dim, format!("   {row}")));
        }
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

    #[test]
    fn enter_after_text_meant_for_the_prompt_answers_nothing() {
        let mut open = OpenBox::default();
        open.key(&Key::Up);
        open.stray();
        assert_eq!(open.key(&Key::Enter), None);
        assert_eq!(open.key(&Key::Up), None);
        assert_eq!(open.key(&Key::Enter), Some(Opened::Keep));
        open.stray();
        assert_eq!(open.key(&Key::Esc), Some(Opened::No));
    }
}
