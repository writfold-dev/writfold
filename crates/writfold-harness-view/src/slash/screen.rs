//! `/model` in one screen (#1375): ↑ and ↓ choose the model, ← and → the
//! level under it, and Enter takes both. The slider has its rows first and
//! the list what is left, so both are on the screen when Enter takes them.
use super::{Did, Key, Menu};
use crate::cells::{Room, fit_line};
use crate::{
    effort,
    line::{Line, Tone},
    list::{self, Around, List, Row},
    models::{self, Models},
    status,
};

/// The rows of the screen that are never the list's or the slider's, besides
/// the status line's: a row of the transcript and the prompt.
const CHROME: usize = 4;

/// What is drawn under the list of models.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Screen {
    pub lines: Vec<Line>,
    /// Not even the marked model and its effort fit: `lines` says so, and
    /// Enter is to change nothing.
    pub short: bool,
}

/// What Enter would take cannot be shown.
const SHORT: &str = "too short to choose here · type /model ID EFFORT";

/// The optional rows a short terminal has room for.
#[derive(Default)]
struct Kept {
    /// Rows of the slider: the stops, the row under them, the title.
    slider: usize,
    models: usize,
    note: bool,
    header: bool,
    gap: bool,
    tail: bool,
}

/// What `count` models take when `shown` of them are listed: their rows, and
/// one that counts the others.
fn cost(shown: usize, count: usize) -> usize {
    shown.saturating_add(usize::from(count > shown))
}

/// Share `space` rows among the parts, the most needed first; none when the
/// marked model, its effort and the count of the others do not fit.
fn share(space: usize, count: usize, noted: bool) -> Option<Kept> {
    let essential = cost(1, count).saturating_add(1);
    let mut left = space.checked_sub(essential)?;
    let mut take = |rows: usize| {
        let fits = rows <= left;
        if fits {
            left = left.saturating_sub(rows);
        }
        fits
    };
    let mut kept = Kept {
        slider: 1,
        models: 1,
        ..Kept::default()
    };
    let grow = |kept: &mut Kept, to: usize, take: &mut dyn FnMut(usize) -> bool| {
        while kept.models < to {
            let next = kept.models.saturating_add(1);
            // The last row takes the place of the count.
            if !take(cost(next, count).saturating_sub(cost(kept.models, count))) {
                break;
            }
            kept.models = next;
        }
    };
    if take(1) {
        kept.slider = 2;
    }
    kept.note = noted && take(1);
    grow(&mut kept, count.min(3), &mut take);
    if kept.slider == 2 && take(1) {
        kept.slider = 3;
    }
    kept.header = take(1);
    kept.gap = take(1);
    grow(&mut kept, count.min(list::SHOWN), &mut take);
    kept.tail = take(1);
    Some(kept)
}

impl Menu {
    /// The list and the slider under it on a terminal of `height` rows, of
    /// which `taken` are a running turn's and the agents'. `said` is what a
    /// key just said; with nothing said, the list has its hint.
    pub fn screen(
        &self,
        models: &Models,
        (header, rows): (&str, &[Row]),
        said: Option<&str>,
        room: Room,
        (height, taken): (usize, usize),
    ) -> Screen {
        let dim = |words: &str| {
            let line = Line::new(Tone::Dim, format!("  {words}"));
            fit_line(line, room)
        };
        let Some(line) = self.on(rows) else {
            return Screen {
                lines: self.lines((header, rows), room),
                short: false,
            };
        };
        let levels = effort::levels(models, line);
        let at = self.level(&levels);
        if !models.groups.is_empty() {
            let under = said.or_else(|| models::hint(models));
            let focus = self.list.at(rows);
            let lines = models::grouped::draw(models, rows, focus, at, under, room);
            return Screen {
                lines,
                short: false,
            };
        }
        let under = said.or_else(|| models::hint(models));
        let blank = || Line::new(Tone::Plain, "");
        let mut lines = self.lines((header, rows), room);
        lines.extend(under.map(dim));
        lines.push(blank());
        let height_left = height.saturating_sub(taken);
        lines.extend(effort::under(models, line, at, room, height_left));
        lines.push(blank());
        let chrome = CHROME.saturating_add(status::rows(height));
        let space = height_left.saturating_sub(chrome);
        if lines.len() <= space {
            return Screen {
                lines,
                short: false,
            };
        }
        let Some(kept) = share(space, rows.len(), said.is_some()) else {
            return Screen {
                lines: vec![dim(SHORT)],
                short: true,
            };
        };
        let around = Around {
            header: Some(header),
            more: "type to filter",
        };
        let mut lines = Vec::new();
        if kept.header {
            lines.extend(self.list.lines(&[], around, room));
        }
        let (listed, above, below) = self.list.around(rows, room, kept.models);
        lines.extend(listed);
        let hidden: Vec<String> = [(above, "above"), (below, "below")]
            .into_iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, side)| format!("{count} {side}"))
            .collect();
        if !hidden.is_empty() {
            let hidden = hidden.join(" · ");
            lines.push(dim(&format!("… {hidden} · {}", around.more)));
        }
        if kept.note {
            lines.extend(under.map(dim));
        }
        if kept.gap {
            lines.push(blank());
        }
        lines.extend(effort::short_under(models, line, at, room, kept.slider));
        if kept.tail {
            lines.push(blank());
        }
        Screen {
            lines,
            short: false,
        }
    }

    /// Where the cursor of the slider under the list stands.
    pub fn level(&self, levels: &[Row]) -> Option<usize> {
        let moved =
            (self.level.focused()).and_then(|id| levels.iter().position(|row| row.id == id));
        moved.or_else(|| effort::opened(levels))
    }

    /// Put the slider's cursor on the level at `at`; nothing runs.
    fn stand(&mut self, levels: &[Row], at: usize) -> Option<Did> {
        self.level = List::on(levels.get(at)?.id.clone());
        None
    }

    /// One key at the list of models; `levels` are the slider's rows for the
    /// model in focus, none where it has no slider.
    pub fn model_key(
        &mut self,
        key: Key,
        typed: &str,
        rows: &[Row],
        levels: &[Row],
    ) -> Option<Did> {
        match key {
            Key::Lower => self.stand(levels, self.level(levels)?.saturating_sub(1)),
            Key::Higher => {
                let last = levels.len().saturating_sub(1);
                self.stand(levels, self.level(levels)?.saturating_add(1).min(last))
            }
            Key::List(list::Key::Enter) => {
                let level = self.level(levels).and_then(|at| levels.get(at));
                let model = self.on(rows).map(str::trim_end);
                let run = level.map(|row| row.id.as_str()).or(model);
                Some(Did::Run(run.unwrap_or_else(|| typed.trim()).to_owned()))
            }
            Key::List(_) => {
                // Another model's slider starts again.
                self.level = List::default();
                self.key(key, typed, rows)
            }
            Key::Tab | Key::Esc | Key::Allow => self.key(key, typed, rows),
        }
    }
}
