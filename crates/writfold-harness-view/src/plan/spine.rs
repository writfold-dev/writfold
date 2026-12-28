//! The spine: one row a step with its gates beside it, and under an open
//! step what each gate says, the records it rests on and the next command.
use crate::cells::{Room, cells, pad, wrap};
use crate::line::{Line, Tone};
use writfold_domain::plan_view::{How, Plan, Premise, State, Step};

use super::words::{self, safe};
use super::{About, BESIDE, Item, Reading, Row, head};

/// Below this the rows between the steps go.
const AIRY: usize = 80;
/// Below this the gates' names give way to how many there are.
const NAMED: usize = 60;

/// What the rows are laid from.
#[derive(Clone, Copy)]
pub(super) struct Seen<'a> {
    pub(super) plan: &'a Plan,
    pub(super) reading: &'a Reading,
    pub(super) cursor: Option<Item>,
    pub(super) about: &'a About,
    pub(super) room: Room,
}

/// The widths of the name and word columns.
fn columns(width: usize) -> (usize, usize) {
    match width {
        100.. => (22, 14),
        70.. => (17, 12),
        _ => (16, 10),
    }
}

impl Seen<'_> {
    pub(super) fn current(&self) -> Option<usize> {
        self.plan.place().map(|(at, _)| at.saturating_sub(1))
    }

    fn beside(&self) -> bool {
        self.room.width >= BESIDE
    }

    fn open(&self, at: usize) -> bool {
        self.current() == Some(at) || self.reading.opened.contains(&at)
    }

    /// The stroke that joins the rows of step `at` to the next one, solid
    /// as far as the work has come.
    fn stroke(&self, at: usize) -> (Tone, &'static str) {
        match self.current() {
            Some(current) if at == current => (Tone::Amber, "│"),
            Some(current) if at > current => (Tone::Faint, "┆"),
            _ => (Tone::Faint, "│"),
        }
    }

    /// The row between step `at` and the next.
    pub(super) fn join(&self, at: usize, airy: bool) -> Option<Row> {
        let last = at.saturating_add(1) >= self.plan.steps.len();
        if !airy || last || self.room.width < AIRY {
            return None;
        }
        let stroke = match self.current() {
            Some(current) if at >= current => "┆",
            _ => "│",
        };
        let line = Line::parts(&[(Tone::Plain, "  "), (Tone::Faint, stroke)]);
        Some((None, line))
    }

    /// The step's own row.
    fn head(&self, at: usize, step: &Step) -> Line {
        let ((sign, sign_tone), (word, word_tone)) = words::step(step);
        let (name_width, word_width) = columns(self.room.width);
        let focus = self.cursor == Some(Item::Step(at));
        let mut line = Line::new(Tone::Accent, if focus { "▸ " } else { "  " });
        line.push(sign_tone, sign);
        let indent = "  ".repeat(usize::from(step.depth));
        let number = format!("{indent} {:>2}  ", at.saturating_add(1));
        line.push(Tone::Dim, &number);
        let tone = match step.how {
            How::Current => Tone::Strong,
            How::Later | How::Skipped { .. } => Tone::Dim,
            How::Done { .. } => Tone::Plain,
        };
        let name_width = name_width.saturating_sub(indent.len());
        let name = pad(&safe(&step.name), name_width, self.room.measure);
        line.push(tone, &name);
        line.push(Tone::Plain, " ");
        let word = pad(&word, word_width.saturating_sub(1), self.room.measure);
        line.push(word_tone, &word);
        line.push(Tone::Plain, " ");
        self.trailing(&mut line, step);
        flags(&mut line, step);
        line
    }

    /// What stands after the word.
    fn trailing(&self, line: &mut Line, step: &Step) {
        match &step.how {
            How::Skipped { reason, by, .. } => {
                let said = match self.room.width >= AIRY {
                    true => format!("“{}” · by {}", safe(reason), safe(by)),
                    false => format!("by {}", safe(by)),
                };
                line.push(Tone::Dim, &said);
            }
            How::Done { .. } if step.stale => {
                let lost = head::lost(step).join(", ");
                line.push(Tone::Plain, &format!("no longer holds: {lost}"));
            }
            // Beside the spine, the step in full is at the right.
            How::Current if !self.beside() => self.owes(line, step),
            How::Later | How::Current | How::Done { .. } => self.named(line, step),
        }
    }

    fn owes(&self, line: &mut Line, step: &Step) {
        if let Some(rounds) = step.rounds {
            let said = format!("round {} of at most {}", rounds.round, rounds.max);
            line.push(Tone::Plain, &said);
            if rounds.spent {
                line.push(Tone::Plain, " · no round is left");
                return;
            }
            line.push(Tone::Plain, " · ");
        }
        if !self.plan.judged || step.gates.is_empty() {
            return;
        }
        let owed = step.gates.iter().filter(|g| !g.met).count();
        let of = step.gates.len();
        let said = match owed {
            0 => "owes nothing".to_owned(),
            _ => format!("owes {owed} of {of} gates"),
        };
        line.push(Tone::Plain, &said);
    }

    /// The gates of a step, each by name; where they do not fit, how many.
    fn named(&self, line: &mut Line, step: &Step) {
        if matches!(step.how, How::Skipped { .. }) || step.gates.is_empty() {
            return;
        }
        let names = gate_names(step);
        let used = cells(&line.text, self.room.measure);
        let need = cells(&names.text, self.room.measure);
        if self.room.width < NAMED || used.saturating_add(need) > self.room.width {
            let n = step.gates.len();
            let gates = if n == 1 { "gate" } else { "gates" };
            line.push(Tone::Dim, &format!("{n} {gates}"));
            return;
        }
        for (tone, text) in names.runs() {
            line.push(tone, text);
        }
    }

    /// A row under an open step, on the spine.
    fn under(&self, at: usize, parts: &[(Tone, &str)]) -> Line {
        let (tone, stroke) = self.stroke(at);
        let mut line = Line::parts(&[(Tone::Plain, "  "), (tone, stroke), (Tone::Plain, "     ")]);
        for (tone, text) in parts {
            line.push(*tone, text);
        }
        line
    }

    fn gate_rows(&self, at: usize, step: &Step, out: &mut Vec<Row>) {
        // A gate's detail starts where a step's words after its own do.
        let (pad_name, pad_word) = match self.room.width {
            100.. => (12, 21),
            70.. => (12, 14),
            _ => (9, 14),
        };
        for (n, gate) in step.gates.iter().enumerate() {
            let (sign, sign_tone) = words::gate_sign(gate.state);
            let (word, tone) = words::gate_word(gate.state);
            let name = pad(&safe(&gate.id), pad_name, self.room.measure);
            let detail = match (gate.state, gate.at_close) {
                (State::Stale, Some(_)) => "it held when the step was closed".into(),
                _ => words::evidence(gate, self.about, self.room.width >= AIRY),
            };
            let parts = [
                (sign_tone, sign),
                (Tone::Plain, &format!(" {name} ")),
                (tone, &pad(word, pad_word, self.room.measure)),
                (Tone::Plain, " "),
                (Tone::Dim, &detail),
            ];
            out.push((Some(Item::Gate(at, n)), self.under(at, &parts)));
            if gate.state == State::Failed
                && let Some(path) = &gate.evidence
            {
                let said = format!("              {} · enter opens it", safe(path));
                out.push((None, self.under(at, &[(Tone::Dim, &said)])));
            }
        }
    }

    fn skipped(&self, at: usize, step: &Step, out: &mut Vec<Row>) {
        let How::Skipped {
            reason,
            by,
            recorded,
        } = &step.how
        else {
            return;
        };
        let when = words::time(recorded, self.about.zone);
        let by: Vec<String> = [Some(safe(by)), when].into_iter().flatten().collect();
        for (what, said) in [
            ("why         ", safe(reason)),
            ("by          ", by.join(" · ")),
        ] {
            let parts = [(Tone::Dim, what), (Tone::Plain, said.as_str())];
            out.push((None, self.under(at, &parts)));
        }
    }

    fn premise(&self, at: usize, premise: &Premise) -> Row {
        let now = premise.now.as_deref().unwrap_or("gone");
        let parts = [
            (Tone::Warn, "! "),
            (Tone::Plain, &format!("{}   ", safe(&premise.record))),
            (Tone::Warn, &safe(&premise.word)),
            (
                Tone::Dim,
                &format!("   recorded {}, now {now}", premise.recorded),
            ),
        ];
        (None, self.under(at, &parts))
    }

    /// The rows under an open step.
    pub(super) fn detail(&self, at: usize, step: &Step) -> Vec<Row> {
        let mut out = Vec::new();
        self.skipped(at, step, &mut out);
        self.gate_rows(at, step, &mut out);
        out.extend(step.premises.iter().map(|p| self.premise(at, p)));
        if step.stale {
            let said = "Done stays done, and the current step does not move back.";
            out.push((None, self.under(at, &[(Tone::Dim, said)])));
        }
        if let Some(next) = &step.next {
            self.next(at, next, &mut out);
        }
        out
    }

    /// The command that settles the step, whole, over as many rows as it
    /// takes.
    fn next(&self, at: usize, next: &str, out: &mut Vec<Row>) {
        let width = self.room.width.saturating_sub(14).max(10);
        let parts = wrap(&safe(next), width, self.room.measure);
        for (n, part) in parts.into_iter().enumerate() {
            let label = if n == 0 { "next: " } else { "      " };
            let parts = [(Tone::Warn, label), (Tone::Plain, part.as_str())];
            out.push((None, self.under(at, &parts)));
        }
    }

    /// A step: its row, and what is under it when it is open.
    pub(super) fn step(&self, at: usize, step: &Step) -> Vec<Row> {
        let mut out = vec![(Some(Item::Step(at)), self.head(at, step))];
        if self.open(at) && !self.beside() {
            out.extend(self.detail(at, step));
        }
        out
    }
}

fn gate_names(step: &Step) -> Line {
    let mut names = Line::new(Tone::Plain, "");
    for (n, gate) in step.gates.iter().enumerate() {
        let (sign, tone) = words::gate_sign(gate.state);
        if n > 0 {
            names.push(Tone::Plain, "   ");
        }
        names.push(tone, sign);
        let name = match gate.state {
            State::Later | State::Judging => Tone::Dim,
            State::Open
            | State::Satisfied
            | State::Stale
            | State::Failed
            | State::Unknown
            | State::Attested
            | State::Waived
            | State::Undefined => Tone::Plain,
        };
        names.push(name, &format!(" {}", safe(&gate.id)));
        if gate.state == State::Attested {
            names.push(Tone::Dim, " attested");
        }
    }
    names
}

fn flags(line: &mut Line, step: &Step) {
    for flag in &step.flags {
        match flag.as_str() {
            "locked" => line.push(Tone::Dim, "  locked: it cannot be skipped"),
            other => {
                let other = safe(&other.replace('-', " "));
                line.push(Tone::Warn, &format!("  ! {other}"));
            }
        }
    }
}
