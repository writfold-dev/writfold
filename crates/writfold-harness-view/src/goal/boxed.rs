//! The box `/goal` shows before anything is opened. The operator typed the
//! command, so Enter approves; Esc leaves everything as it was. A paste goes
//! to the prompt, and nothing typed there is an answer: when the box has the
//! keyboard, [`crate::keyboard`] says.
use super::Stated;
use crate::{
    cells::{self, Room},
    decide::{Key, Painted},
    keyboard,
    line::{Line, Tone},
};

/// The cells of a row's name.
const NAME: usize = 11;

/// The box of one goal.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GoalBox {
    pub stated: Stated,
    /// A turn runs: approving starts none.
    pub running: bool,
    /// Something was typed that is no answer: Enter does not approve until an
    /// arrow says the box is meant.
    typing: bool,
}

impl GoalBox {
    pub fn new(stated: Stated, running: bool) -> Self {
        GoalBox {
            stated,
            running,
            ..GoalBox::default()
        }
    }

    /// Take one key: whether the operator approved, once they said.
    pub fn key(&mut self, key: &Key) -> Option<bool> {
        match key {
            Key::Esc => return Some(false),
            Key::Enter if !self.typing => return Some(true),
            Key::Up | Key::Down => self.typing = false,
            Key::Char(_) | Key::Backspace => self.typing = true,
            Key::Enter
            | Key::Digit(_)
            | Key::Yes
            | Key::No
            | Key::Click(_)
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

    /// The box in `room`. `holds`: it has the keyboard.
    pub fn paint(&self, room: Room, holds: bool) -> Painted {
        let mut out = Painted::default();
        let width = room.width.saturating_sub(3).max(1);
        let push = |out: &mut Painted, line: Line| out.lines.push(cells::fit_line(line, room));
        let row = |out: &mut Painted, name: &str, tone: Tone, text: &str| {
            let room_left = width.saturating_sub(NAME).max(1);
            for (at, part) in cells::wrap(text, room_left, room.measure)
                .iter()
                .enumerate()
            {
                let name = if at == 0 { name } else { "" };
                let mut line = Line::new(Tone::Faint, "│  ");
                line.push(Tone::Dim, &format!("{name:<NAME$}"));
                line.push(tone, part);
                push(out, line);
            }
        };
        let blank = |out: &mut Painted| push(out, Line::new(Tone::Faint, "│"));
        push(&mut out, Line::new(Tone::Faint, "╭─   goal"));
        blank(&mut out);
        let ask = Line::parts(&[
            (Tone::Faint, "│  "),
            (Tone::Strong, "Hold this session to a goal?"),
        ]);
        push(&mut out, ask);
        blank(&mut out);
        if !self.stated.words.is_empty() {
            row(&mut out, "goal", Tone::Plain, &self.stated.words);
        }
        let (reached, command) = self.stated.reached();
        row(&mut out, "reached", Tone::Plain, reached);
        if let Some(command) = command {
            row(&mut out, "", Tone::Strong, &format!("$ {command}"));
        }
        row(&mut out, "bound", Tone::Plain, &Stated::bound());
        blank(&mut out);
        let keeps = Line::parts(&[
            (Tone::Faint, "│  "),
            (Tone::Dim, "What the agent may do does not change."),
        ]);
        push(&mut out, keeps);
        blank(&mut out);
        if !holds {
            push(&mut out, keyboard::row(room));
            return out;
        }
        let enter = match self.running {
            true => " approve",
            false => " approve and start",
        };
        let keys = match self.typing {
            true => Line::parts(&[
                (Tone::Faint, "╰─ "),
                (Tone::Dim, "typing does not approve: ↑ first · esc no goal"),
            ]),
            false => Line::parts(&[
                (Tone::Faint, "╰─ "),
                (Tone::Plain, "esc"),
                (Tone::Dim, " no goal      "),
                (Tone::Plain, "enter"),
                (Tone::Dim, enter),
            ]),
        };
        push(&mut out, keys);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_approves_and_typed_words_do_not() {
        let mut boxed = GoalBox::default();
        assert_eq!(boxed.key(&Key::Char('y')), None);
        assert_eq!(boxed.key(&Key::Enter), None, "typed words");
        assert_eq!(boxed.key(&Key::Up), None);
        assert_eq!(boxed.key(&Key::Enter), Some(true));
        assert_eq!(boxed.key(&Key::Esc), Some(false));
    }
}
