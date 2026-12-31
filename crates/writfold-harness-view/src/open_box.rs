//! The box that says what open means (#1298), shown when the operator asks
//! for it and has not allowed it yet. It starts on No, and no letter or
//! digit answers by itself.
mod send_provider;
pub use send_provider::{SendProviderAnswer, SendProviderBox};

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

/// Choice on the "open run is about another folder" box (#952).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OtherRunChoice {
    /// Option 1 (default): leave and print the command to continue there.
    Leave,
    /// Option 2: work here under a new run; the open run stays as it is.
    WorkHere,
}

/// Box shown before the first prompt when the KB's open run belongs to another
/// checkout (#952, `docs/design/start.md#startrun`). Starts on Leave (index 0).
#[derive(Clone, Debug, Default)]
pub struct OtherRunBox {
    pub run_id: String,
    pub title: String,
    pub step: Option<String>,
    pub about_folder: String,
    pub about_branch: Option<String>,
    pub here_folder: String,
    pub here_branch: Option<String>,
    focus: usize,
}

impl OtherRunBox {
    pub fn key(&mut self, key: &Key) -> Option<OtherRunChoice> {
        match key {
            Key::Esc => Some(OtherRunChoice::Leave),
            Key::Up => {
                self.focus = 0;
                None
            }
            Key::Down => {
                self.focus = 1;
                None
            }
            Key::Digit(1) => {
                self.focus = 0;
                None
            }
            Key::Digit(2) => {
                self.focus = 1;
                None
            }
            Key::Enter => Some(if self.focus == 0 {
                OtherRunChoice::Leave
            } else {
                OtherRunChoice::WorkHere
            }),
            Key::Click(at) if *at < 2 => {
                if *at == self.focus {
                    Some(if *at == 0 {
                        OtherRunChoice::Leave
                    } else {
                        OtherRunChoice::WorkHere
                    })
                } else {
                    self.focus = *at;
                    None
                }
            }
            _ => None,
        }
    }

    pub fn paint(&self, room: Room, holds: bool) -> Painted {
        let mut out = Painted::default();
        let push = |out: &mut Painted, line: Line| out.lines.push(fit_line(line, room));
        push(
            &mut out,
            Line::parts(&[
                (Tone::Faint, "┌─ "),
                (Tone::Warn, "! The open run is about another folder"),
            ]),
        );
        let run_desc = match (self.title.is_empty(), &self.step) {
            (true, None) => self.run_id.clone(),
            (false, None) => format!("{} · {}", self.run_id, self.title),
            (true, Some(step)) => format!("{} · {step}", self.run_id),
            (false, Some(step)) => format!("{} · {} · {step}", self.run_id, self.title),
        };
        let about = match &self.about_branch {
            Some(branch) => format!("{} · {branch}", self.about_folder),
            None => self.about_folder.clone(),
        };
        let here = match &self.here_branch {
            Some(branch) => format!("{} · {branch}", self.here_folder),
            None => self.here_folder.clone(),
        };
        let val_w = room.width.saturating_sub(15).max(1);
        for (label, value) in [
            ("THE RUN     ", run_desc),
            ("IS ABOUT    ", about),
            ("YOU ARE IN  ", here),
        ] {
            let escaped = crate::decide::escape(&value);
            for (idx, row) in wrap(&escaped, val_w, room.measure).into_iter().enumerate() {
                let mut line = Line::new(Tone::Faint, "│  ");
                line.push(Tone::Dim, if idx == 0 { label } else { "            " });
                line.push(Tone::Plain, &row);
                push(&mut out, line);
            }
        }
        self.paint_choices(&mut out, room, holds);
        out
    }

    fn paint_choices(&self, out: &mut Painted, room: Room, holds: bool) {
        let push = |out: &mut Painted, line: Line| out.lines.push(fit_line(line, room));
        push(
            out,
            Line::new(
                Tone::Faint,
                format!("├{}", "─".repeat(room.width.saturating_sub(1))),
            ),
        );
        let options = [
            (
                "Leave, and print the command that goes on with the run there",
                "",
            ),
            (
                "Work here, under a new run",
                "  · the open run stays as it is",
            ),
        ];
        for (at, (label, tail)) in options.iter().enumerate() {
            let focused = at == self.focus;
            let mut line = Line::new(Tone::Faint, "│  ");
            line.push(Tone::Accent, if focused { "▸ " } else { "  " });
            line.push(Tone::Dim, &format!("[{}] ", at.saturating_add(1)));
            line.push(Tone::Strong, label);
            if !tail.is_empty() {
                line.push(Tone::Dim, tail);
            }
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
        push(
            out,
            Line::parts(&[
                (Tone::Faint, "└─ "),
                (Tone::Plain, "ESC"),
                (Tone::Dim, " leave   "),
                (Tone::Plain, "ENTER"),
                (Tone::Dim, " choose   "),
                (Tone::Plain, "↑↓"),
                (Tone::Dim, " move   "),
                (Tone::Plain, "1 2"),
                (Tone::Dim, " pick"),
            ]),
        );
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
    fn other_run_box_starts_on_leave_and_esc_leaves() {
        let mut box_ = OtherRunBox {
            run_id: "run-20261221-timeout".into(),
            title: "Restore the 5 ms default".into(),
            step: Some("step 2 of 4, fix".into()),
            about_folder: "~/work/harbor".into(),
            about_branch: Some("fix/timeout-default".into()),
            here_folder: "~/work/harbor-docs".into(),
            here_branch: Some("main".into()),
            focus: 0,
        };
        let room = Room {
            draw: crate::cells::Draw::Full,
            width: 100,
            measure: |_| 1,
        };
        let painted = box_.paint(room, true);
        let text: String = painted
            .lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            text.contains("The open run is about another folder"),
            "{text}"
        );
        assert!(text.contains("run-20261221-timeout"), "{text}");
        assert!(text.contains("~/work/harbor"), "{text}");
        assert!(text.contains("~/work/harbor-docs"), "{text}");
        assert_eq!(box_.key(&Key::Enter), Some(OtherRunChoice::Leave));
        assert_eq!(box_.key(&Key::Esc), Some(OtherRunChoice::Leave));
        assert_eq!(box_.key(&Key::Down), None);
        assert_eq!(box_.key(&Key::Enter), Some(OtherRunChoice::WorkHere));
    }
}
