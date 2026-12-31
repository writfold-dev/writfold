//! The box that offers to record an unhomed repository as an asset of a KB project (#1063).
//! Starts on No; shows the exact JSON record bytes that Yes will write.
use super::{AROUND, Choice, LEAST, NAME, Reading, Rows, gutter, push};
use crate::cells::{Room, wrap};
use crate::{
    decide::{self, Key, Painted},
    keyboard,
    line::{Fill, Line, Tone},
};

/// The box that offers to record an unhomed repository as an asset of a KB project (#1063).
#[derive(Clone, Debug, Default)]
pub struct HomeOffer {
    pub project: String,
    pub path: String,
    pub record_json: String,
    pub reading: Reading,
}

impl HomeOffer {
    pub fn long(&self) -> bool {
        self.reading.total > self.reading.window
    }

    fn at(&self) -> usize {
        self.reading.focus.unwrap_or(1)
    }

    fn on(&mut self, at: usize) {
        if at < 2 {
            self.reading.focus = Some(at);
        }
    }

    fn chosen(&self, at: usize) -> Option<Choice> {
        match at {
            0 if self.reading.seen_end => Some(Choice::Yes),
            1 => Some(Choice::No),
            _ => None,
        }
    }

    /// Take one key; starts on No and ignores typed words until an arrow or click.
    pub fn key(&mut self, key: &Key) -> Option<Choice> {
        match key {
            Key::Up | Key::Down | Key::Click(_) => self.reading.typing = false,
            Key::Yes | Key::No | Key::Char('y' | 'n') | Key::Digit(_) | Key::Enter
                if self.reading.typing =>
            {
                return None;
            }
            Key::Char('y' | 'n') => {}
            Key::Char(' ') if !self.reading.typing => {}
            Key::Char(_) | Key::Backspace => {
                self.reading.typing = true;
                self.reading.focus = Some(1);
            }
            _ => {}
        }
        match key {
            Key::Enter => return self.chosen(self.at()),
            Key::Esc => return Some(Choice::Later),
            Key::Yes | Key::Char('y') => self.on(0),
            Key::No | Key::Char('n') => self.on(1),
            Key::Digit(n) => self.on(usize::from(*n).wrapping_sub(1)),
            Key::Up => self.on(0),
            Key::Down => self.on(1),
            Key::PageDown | Key::Char(' ') => self.reading.moved(true, self.reading.window),
            Key::PageUp => self.reading.moved(false, self.reading.window),
            Key::Wheel(down) => self.reading.moved(*down, 1),
            Key::Click(at) if *at == self.at() => return self.chosen(*at),
            Key::Click(at) => self.on(*at),
            _ => {}
        }
        None
    }

    pub fn paint(&mut self, room: Room, height: usize, holds: bool) -> Painted {
        let mut out = Painted::default();
        let width = room.width.saturating_sub(3).max(1);
        push(
            &mut out,
            room,
            Line::parts(&[
                (Tone::Faint, "┌─ "),
                (Tone::TabOpen, " KB HOME "),
                (Tone::Dim, "  first start in this repository"),
            ]),
        );
        let q = format!(
            "Record this repository as an asset of project {}, so that a brief here is about it?",
            decide::escape(&self.project)
        );
        for row in wrap(&q, width, room.measure) {
            push(&mut out, room, gutter(&[(Tone::Strong, &row)]));
        }
        for row in wrap(
            "Uncommitted in the KB until you commit it.",
            width,
            room.measure,
        ) {
            push(&mut out, room, gutter(&[(Tone::Dim, &row)]));
        }
        push(&mut out, room, Line::new(Tone::Faint, "│"));
        let body = self.body_rows(width, room);
        let window = height.saturating_sub(AROUND).max(LEAST);
        self.reading.scroll = self.reading.scroll.min(body.len().saturating_sub(window));
        let end = self.reading.scroll.saturating_add(window).min(body.len());
        self.reading.seen_end |= end == body.len();
        (self.reading.window, self.reading.total) = (window, body.len());
        for row in body.into_iter().take(end).skip(self.reading.scroll) {
            push(&mut out, room, row);
        }
        self.paint_choices(&mut out, room, holds);
        out
    }

    fn body_rows(&self, width: usize, room: Room) -> Vec<Line> {
        let mut rows = Rows {
            named: width.saturating_sub(NAME).max(1),
            measure: room.measure,
            all: Vec::new(),
        };
        rows.put("FILE", &self.path, true);
        let mut body = rows.all;
        for line in self.record_json.lines() {
            let escaped = decide::escape(line);
            for part in decide::command_lines(&escaped, width, room.measure) {
                body.push(gutter(&[(Tone::Plain, &part.text)]));
            }
        }
        body
    }

    fn paint_choices(&self, out: &mut Painted, room: Room, holds: bool) {
        push(
            out,
            room,
            Line::new(
                Tone::Faint,
                format!("├{}", "─".repeat(room.width.saturating_sub(1))),
            ),
        );
        let choices = [
            format!("Yes, write {}", decide::escape(&self.path)),
            "No, do not ask again for this repository".to_owned(),
        ];
        for (at, label) in choices.iter().enumerate() {
            let focused = at == self.at();
            let mark = if focused { "▸ " } else { "  " };
            let number = format!("[{}] ", at.saturating_add(1));
            let line = gutter(&[
                (Tone::Accent, mark),
                (Tone::Dim, &number),
                (Tone::Strong, label),
            ]);
            out.hits.push((out.lines.len(), at));
            push(
                out,
                room,
                if focused {
                    line.filled(Fill::Focus)
                } else {
                    line
                },
            );
        }
        if !holds {
            push(out, room, keyboard::row(room));
            return;
        }
        let foot = if self.reading.typing {
            Line::parts(&[
                (Tone::Faint, "└─ "),
                (
                    Tone::Dim,
                    "typing does not answer: ↑ or ↓ first · ESC asks again next time",
                ),
            ])
        } else {
            Line::parts(&[
                (Tone::Faint, "└─ "),
                (Tone::Plain, "ESC"),
                (Tone::Dim, " asks again next time   "),
                (Tone::Plain, "ENTER"),
                (Tone::Dim, " answers   "),
                (Tone::Plain, "↑↓"),
                (Tone::Dim, " move"),
            ])
        };
        push(out, room, foot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_offer_starts_on_no_and_shows_exact_record() {
        let room = Room {
            draw: crate::cells::Draw::Full,
            width: 80,
            measure: |_| 1,
        };
        let mut box_ = HomeOffer {
            project: "alpha".into(),
            path: "inventory/assets/demo.json".into(),
            record_json: "{\n  \"id\": \"demo\"\n}\n".into(),
            reading: Reading::default(),
        };
        let painted = box_.paint(room, 40, true);
        let text: String = painted
            .lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            text.contains("Record this repository as an asset of project alpha"),
            "{text}"
        );
        assert!(text.contains("\"id\": \"demo\""), "{text}");
        assert_eq!(box_.key(&Key::Enter), Some(Choice::No));
        assert_eq!(box_.key(&Key::Up), None);
        assert_eq!(box_.key(&Key::Enter), Some(Choice::Yes));
        assert_eq!(box_.key(&Key::Esc), Some(Choice::Later));
    }
}
