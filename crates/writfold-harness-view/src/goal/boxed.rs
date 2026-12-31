//! The box `/goal` shows before anything is opened (#1600, #1602, #1603, #1652).
//! Enter approves; `r` edits the request allowance; Esc leaves everything as it was.
use super::Stated;
use crate::{
    cells::{self, Room},
    decide::{Key, Painted},
    keyboard,
    line::{Line, Tone},
};

/// The cells of a row's name.
const NAME: usize = 11;

/// Display rows for a `/goal plan` approval box (#1652).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PlanOfferView {
    pub plan_line: String,
    pub by_host: bool,
    pub checks_line: String,
    pub bare_open: Vec<String>,
    pub bare_done: Vec<String>,
    pub digest: u64,
    pub moved: bool,
}

/// The box of one goal.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GoalBox {
    pub stated: Stated,
    /// A turn runs: approving starts none.
    pub running: bool,
    /// Gate check already passed and must pass again after approval (#1603).
    pub already_passed: bool,
    /// Plan-goal preview rows (#1652).
    pub plan: Option<PlanOfferView>,
    /// Something was typed that is no answer: Enter does not approve until an
    /// arrow says the box is meant.
    typing: bool,
    /// `r` opened request-count editing; holds the digit buffer while editing.
    editing_requests: Option<String>,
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
        if let Some(buf) = &mut self.editing_requests {
            match key {
                Key::Esc => self.editing_requests = None,
                Key::Enter => {
                    if let Ok(n) = buf.parse::<u64>()
                        && n >= 1
                    {
                        self.stated.requests = n;
                    }
                    self.editing_requests = None;
                }
                Key::Backspace => {
                    buf.pop();
                }
                Key::Digit(d) => {
                    if buf.len() < 6 {
                        buf.push(char::from(b'0' + (*d % 10)));
                    }
                }
                Key::Char(c) if c.is_ascii_digit() && buf.len() < 6 => {
                    buf.push(*c);
                }
                _ => {}
            }
            return None;
        }
        match key {
            Key::Esc => return Some(false),
            Key::Enter if !self.typing => return Some(true),
            Key::Up | Key::Down => self.typing = false,
            Key::Char('r') if !self.typing => {
                self.editing_requests = Some(self.stated.granted().to_string());
            }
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
        let blank = |out: &mut Painted| push(out, Line::new(Tone::Faint, "│"));
        push(
            &mut out,
            Line::parts(&[(Tone::Faint, "┌─ "), (Tone::TabOpen, " GOAL ")]),
        );
        blank(&mut out);
        push(
            &mut out,
            Line::parts(&[
                (Tone::Faint, "│  "),
                (Tone::Strong, "Hold this session to a goal?"),
            ]),
        );
        blank(&mut out);
        if let Some(plan) = &self.plan {
            paint_plan_rows(&mut out, plan, room, width);
        } else {
            paint_goal_rows(&mut out, &self.stated, self.already_passed, room, width);
        }
        let bound_text = match &self.editing_requests {
            Some(buf) => format!("requests: {buf}_  (ENTER keeps · ESC cancels)"),
            None => Stated::bound_for(self.stated.granted()),
        };
        paint_row(&mut out, "BOUND", Tone::Plain, &bound_text, room, width);
        push(
            &mut out,
            Line::new(
                Tone::Faint,
                format!("├{}", "─".repeat(room.width.saturating_sub(1))),
            ),
        );
        push(
            &mut out,
            Line::parts(&[
                (Tone::Faint, "│  "),
                (Tone::Dim, "What the agent may do does not change."),
            ]),
        );
        if !holds {
            push(&mut out, keyboard::row(room));
            return out;
        }
        push(&mut out, self.keys_row());
        out
    }

    fn keys_row(&self) -> Line {
        let enter = if self.running {
            " approve"
        } else {
            " approve and start"
        };
        if self.typing {
            return Line::parts(&[
                (Tone::Faint, "└─ "),
                (Tone::Dim, "typing does not approve: ↑ first · ESC no goal"),
            ]);
        }
        Line::parts(&[
            (Tone::Faint, "└─ "),
            (Tone::Plain, "ESC"),
            (Tone::Dim, " no goal   "),
            (Tone::Plain, "ENTER"),
            (Tone::Dim, enter),
            (Tone::Dim, "   "),
            (Tone::Plain, "r"),
            (Tone::Dim, " another number"),
        ])
    }
}

fn paint_row(out: &mut Painted, name: &str, tone: Tone, text: &str, room: Room, width: usize) {
    let room_left = width.saturating_sub(NAME).max(1);
    for (at, part) in cells::wrap(text, room_left, room.measure)
        .iter()
        .enumerate()
    {
        let label = if at == 0 { name } else { "" };
        let mut line = Line::new(Tone::Faint, "│  ");
        line.push(Tone::Dim, &format!("{label:<NAME$}"));
        line.push(tone, part);
        out.lines.push(cells::fit_line(line, room));
    }
}

fn paint_plan_rows(out: &mut Painted, plan: &PlanOfferView, room: Room, width: usize) {
    if plan.moved {
        paint_row(
            out,
            "NOTICE",
            Tone::Warn,
            "the plan moved while this was open",
            room,
            width,
        );
    }
    paint_row(out, "PLAN", Tone::Plain, &plan.plan_line, room, width);
    let reached = if plan.by_host {
        "when every step closes with its checks"
    } else {
        "when you say so: this plan already has exceptions or a repin"
    };
    paint_row(out, "REACHED", Tone::Plain, reached, room, width);
    if !plan.checks_line.is_empty() {
        paint_row(out, "CHECKS", Tone::Plain, &plan.checks_line, room, width);
    }
    if !plan.bare_open.is_empty() {
        let text = format!(
            "{} open steps have none: the agent’s word closes them: {}",
            plan.bare_open.len(),
            plan.bare_open.join(", ")
        );
        paint_row(out, "NO CHECK", Tone::Warn, &text, room, width);
    }
    if !plan.bare_done.is_empty() {
        let text = format!(
            "{} done steps had none: {}",
            plan.bare_done.len(),
            plan.bare_done.join(", ")
        );
        paint_row(out, "", Tone::Dim, &text, room, width);
    }
}

fn paint_goal_rows(
    out: &mut Painted,
    stated: &Stated,
    already_passed: bool,
    room: Room,
    width: usize,
) {
    if !stated.words.is_empty() {
        paint_row(out, "GOAL", Tone::Plain, &stated.words, room, width);
    }
    let (reached, command) = stated.reached();
    paint_row(out, "REACHED", Tone::Plain, &reached, room, width);
    if let Some(command) = command {
        paint_row(out, "", Tone::Strong, &format!("$ {command}"), room, width);
    }
    if already_passed {
        paint_row(
            out,
            "NOTE",
            Tone::Dim,
            "this check has already passed and must pass again after now",
            room,
            width,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_approves_r_edits_requests_and_typed_words_do_not() {
        let mut boxed = GoalBox::default();
        assert_eq!(boxed.key(&Key::Char('r')), None);
        for _ in 0..3 {
            assert_eq!(boxed.key(&Key::Backspace), None);
        }
        assert_eq!(boxed.key(&Key::Digit(5)), None);
        assert_eq!(boxed.key(&Key::Digit(0)), None);
        assert_eq!(boxed.key(&Key::Enter), None);
        assert_eq!(boxed.stated.granted(), 50);
        assert_eq!(boxed.key(&Key::Char('y')), None);
        assert_eq!(boxed.key(&Key::Enter), None, "typed words");
        assert_eq!(boxed.key(&Key::Up), None);
        assert_eq!(boxed.key(&Key::Enter), Some(true));
        assert_eq!(boxed.key(&Key::Esc), Some(false));
    }
}
