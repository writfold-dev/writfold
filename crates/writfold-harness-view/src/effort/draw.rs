//! The two forms: the track of eight rows and the words of three.
use super::{DEFAULT, Form, columns, last, without};
use crate::cells::{Room, fit_line};
use crate::{
    line::{Line, Tone},
    models::Known,
};
use writfold_harness::event::ModelChoice;

/// The cell of `default`'s stop and of the divider.
const OWN: usize = 5;
const DIVIDER: usize = 11;
/// Where the levels begin.
const LEVELS: usize = 14;
const FASTER: &str = "faster, cheaper";
const THOROUGH: &str = "more thorough";

/// The slider of `model`: eight lines, or three; one for a model that has no
/// slider. `used` is the session's choice, `at` the cursor among `default`
/// and the words, none when the letters `typed` begin no level.
pub fn lines(
    model: &Known,
    (used, own): (Option<&ModelChoice>, Option<&str>),
    at: Option<usize>,
    typed: &str,
    form: Form,
    room: Room,
) -> Vec<Line> {
    if let Some(sentence) = without(model, room) {
        return vec![sentence];
    }
    let words = model.efforts.words();
    let all: Vec<&str> = std::iter::once(DEFAULT)
        .chain(words.iter().copied())
        .collect();
    let in_use = used
        .filter(|used| used.id == model.id)
        .map(|used| used.effort.as_deref().unwrap_or(DEFAULT));
    let used_at = in_use.and_then(|word| all.iter().position(|one| *one == word));
    let cursor = at.and_then(|at| all.get(at).copied());
    let bottom = last(model, (used, own), (cursor, typed), form);
    let marks = Marks {
        all: &all,
        used: used_at,
        at,
        own: own.and_then(|own| all.iter().position(|one| *one == own)),
    };
    let title = |after: &str| {
        Line::parts(&[
            (Tone::Plain, "  "),
            (Tone::Strong, "Effort"),
            (Tone::Dim, &format!(" of {}{after}", model.id)),
        ])
    };
    let lines = match form {
        Form::Track => {
            let blank = || Line::new(Tone::Plain, "");
            let [ends, marker, stops, names] = marks.track(columns(room));
            vec![
                title(""),
                blank(),
                ends,
                marker,
                stops,
                names,
                blank(),
                bottom,
            ]
        }
        Form::Words => {
            let ends = match words.len() {
                1 => String::new(),
                _ => format!(" · {FASTER} to {THOROUGH}"),
            };
            vec![title(&ends), marks.words(), bottom]
        }
    };
    let fit = |line| fit_line(line, room);
    lines.into_iter().map(fit).collect()
}

/// A row written cell by cell; every cell of the slider is one wide.
struct Cells {
    line: Line,
    next: usize,
}

impl Cells {
    fn new() -> Self {
        Cells {
            line: Line::new(Tone::Plain, ""),
            next: 0,
        }
    }

    /// Write `text` at cell `at`, blank up to there.
    fn put(&mut self, at: usize, tone: Tone, text: &str) {
        let gap = " ".repeat(at.saturating_sub(self.next));
        self.line.push(Tone::Plain, &gap);
        self.line.push(tone, text);
        self.next = self.next.max(at).saturating_add(text.chars().count());
    }
}

/// The rows of the list, the one in use and the one under the cursor.
struct Marks<'a> {
    all: &'a [&'a str],
    used: Option<usize>,
    at: Option<usize>,
    /// The level `default` stands for, in parentheses as the line has it.
    own: Option<usize>,
}

/// The cells of a name left of its stop.
fn half(name: &str) -> usize {
    name.len().saturating_sub(1).div_euclid(2)
}

/// The cell of each row's stop, `default` first.
fn stops(all: &[&str], columns: usize) -> Vec<usize> {
    let levels = all.len().saturating_sub(1);
    let first = LEVELS.saturating_add(all.get(1).map_or(0, |name| half(name)));
    let gaps = levels.saturating_sub(1);
    let spread = 36_usize.checked_div(gaps).map_or(0, |wide| wide.max(12));
    let fits = (columns.saturating_sub(3).saturating_sub(first))
        .checked_div(gaps)
        .unwrap_or(0);
    let step = spread.min(fits);
    let level = |n: usize| first.saturating_add(step.saturating_mul(n));
    std::iter::once(OWN).chain((0..levels).map(level)).collect()
}

impl Marks<'_> {
    /// The ends, the cursor's `▼`, the stops and the names.
    fn track(&self, columns: usize) -> [Line; 4] {
        let stops = stops(self.all, columns);
        let named: Vec<(usize, &str, usize)> = (self.all.iter().zip(&stops))
            .map(|(name, stop)| (stop.saturating_sub(half(name)), *name, *stop))
            .collect();
        let divided = || {
            let mut row = Cells::new();
            row.put(DIVIDER, Tone::Faint, "│");
            row
        };
        let mut ends = divided();
        if let [_, first, .., last] = named.as_slice() {
            ends.put(first.0, Tone::Dim, FASTER);
            let end = last.0.saturating_add(last.1.len());
            ends.put(end.saturating_sub(THOROUGH.len()), Tone::Dim, THOROUGH);
        }
        let mut marker = Cells::new();
        let cursor = self.at.and_then(|at| stops.get(at).copied());
        if let Some(stop) = cursor.filter(|stop| *stop < DIVIDER) {
            marker.put(stop, Tone::Accent, "▼");
        }
        marker.put(DIVIDER, Tone::Faint, "│");
        if let Some(stop) = cursor.filter(|stop| *stop > DIVIDER) {
            marker.put(stop, Tone::Accent, "▼");
        }
        let mut line = Cells::new();
        let mut names = Cells::new();
        for (index, (start, name, stop)) in named.iter().enumerate() {
            if index == 1 {
                line.put(DIVIDER, Tone::Faint, "│");
                names.put(DIVIDER, Tone::Faint, "│");
            }
            if index > 1 {
                let between = "─".repeat(stop.saturating_sub(line.next));
                line.put(line.next, Tone::Faint, &between);
            }
            let (glyph, tone) = match () {
                () if self.used == Some(index) => ("●", Tone::Good),
                () if self.at == Some(index) => ("○", Tone::Accent),
                () => ("○", Tone::Dim),
            };
            line.put(*stop, tone, glyph);
            let tone = match self.at == Some(index) {
                true => Tone::Strong,
                false => Tone::Dim,
            };
            match self.own == Some(index) {
                true => names.put(start.saturating_sub(1), tone, &format!("({name})")),
                false => names.put(*start, tone, name),
            }
        }
        [ends.line, marker.line, line.line, names.line]
    }

    /// One row of words: the cursor's in brackets, `●` before the one in use.
    fn words(&self) -> Line {
        let mut line = Line::new(Tone::Plain, " ");
        for (index, name) in self.all.iter().enumerate() {
            if index == 1 {
                line.push(Tone::Plain, " ");
                line.push(Tone::Faint, "│");
                line.push(Tone::Plain, " ");
            }
            if self.at == Some(index) {
                line.push(Tone::Strong, &format!("[{name}]"));
                continue;
            }
            let own = self.own == Some(index);
            match self.used == Some(index) {
                true => line.push(Tone::Good, "●"),
                false => line.push(Tone::Plain, if own { "(" } else { " " }),
            }
            line.push(Tone::Dim, name);
            line.push(Tone::Plain, if own { ")" } else { " " });
        }
        line
    }
}
