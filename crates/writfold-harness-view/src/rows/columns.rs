//! The columns every agent row shares (#947, #1130): where the name, the
//! model and the words start, how wide each number is, and what gives way
//! when the row is narrow. A width only grows while the main agent's turn
//! runs, and a narrower form once taken stays.
use super::{Row, model};
use crate::cells::{Room, cells};
use std::{cell::Cell, ops::Deref};

/// Where the words of a row start, unless a name needs more.
pub(super) const WORDS: usize = 18;
/// The cells between a row's words and its numbers, at least.
pub(super) const GAP: usize = 2;
/// The cells after the model column.
pub(super) const AFTER: usize = 2;
/// The words a row keeps before anything else gives way.
const LEGIBLE: usize = 10;
/// From this width the request count is always whole.
pub(super) const COUNTED: usize = 48;
/// The least of a name that is worth a number's place.
const NAMED: usize = 6;
pub(super) const PART: &str = " · ";

/// The forms a narrow row takes, in the order it takes them.
const PROVIDERS: u8 = 1;
const WORDLESS: u8 = 2;
const COLUMNLESS: u8 = 3;
const UNCOUNTED: u8 = 4;

/// What this turn's rows have had so far, so that nothing moves back.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Held {
    /// The terminal's width the rest was measured in.
    width: usize,
    name: usize,
    model: usize,
    /// The most cells the model column still takes, once an id was cut.
    cut: Option<usize>,
    numbers: [usize; 3],
    form: u8,
}

#[cfg(test)]
impl Held {
    /// Whether nothing moved back since `before`.
    pub(super) fn not_below(&self, before: Held) -> bool {
        self.name >= before.name
            && self.model >= before.model
            && self.form >= before.form
            && (self.numbers.iter().zip(before.numbers)).all(|(now, was)| *now >= was)
            && before
                .cut
                .is_none_or(|was| self.cut.is_some_and(|now| now <= was))
    }
}

impl crate::scene::Scene {
    /// Forget what the agent rows were painted with, so that the next paint
    /// measures them anew.
    pub fn measure_anew(&self) {
        self.held.take();
    }
}

/// [`Held`] as the scene carries it. It is what was painted and not what
/// happened, so two scenes that differ only here are equal.
#[derive(Clone, Debug, Default)]
pub(crate) struct Painted(Cell<Held>);

impl PartialEq for Painted {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Painted {}

impl Deref for Painted {
    type Target = Cell<Held>;

    fn deref(&self) -> &Cell<Held> {
        &self.0
    }
}

/// The columns as laid, the same for every row.
#[derive(Clone, Copy, Debug)]
pub(super) struct Columns {
    /// Where the model column, or else the words, start.
    pub(super) name: usize,
    /// The model column's width; 0 without one.
    pub(super) model: usize,
    /// It shows providers alone.
    pub(super) providers: bool,
    /// The number columns' widths; 0 for one that is dropped.
    pub(super) widths: [usize; 3],
    /// The tokens are followed by their word.
    pub(super) word: bool,
}

impl Columns {
    /// The cell the words start in.
    pub(super) fn words(&self) -> usize {
        match self.model {
            0 => self.name,
            model => self.name.saturating_add(model).saturating_add(AFTER),
        }
    }

    /// A row's model cell, before it is cut to the column.
    pub(super) fn cell(&self, row: &Row, room: Room) -> String {
        match &row.model {
            Some(named) if self.providers => named.elsewhere(),
            Some(named) => named.cut(self.model, room),
            None => String::new(),
        }
    }

    /// The cells of the whole right side.
    pub(super) fn right(&self, room: Room) -> usize {
        let shown = self.widths.iter().filter(|width| **width > 0).count();
        (self.widths.iter().sum::<usize>()).saturating_add(
            shown
                .saturating_sub(1)
                .saturating_mul(cells(PART, room.measure)),
        )
    }

    /// The cells left for a row's words.
    pub(super) fn room_for(&self, row: &Row, room: Room) -> usize {
        let flag = match (row.flag.is_empty(), row.words.is_empty()) {
            (true, _) => 0,
            (false, true) => cells(&row.flag, room.measure),
            (false, false) => {
                cells(&row.flag, room.measure).saturating_add(cells(PART, room.measure))
            }
        };
        (room.width)
            .saturating_sub(self.words())
            .saturating_sub(flag)
            .saturating_sub(self.right(room))
            .saturating_sub(GAP)
    }

    /// The cells the row that lacks most would need to keep its words
    /// readable.
    fn short(&self, rows: &[Row], room: Room) -> usize {
        (rows.iter())
            .map(|row| {
                let wanted = LEGIBLE.min(cells(&row.words, room.measure));
                wanted.saturating_sub(self.room_for(row, room))
            })
            .max()
            .unwrap_or(0)
    }

    /// Whether every row's name keeps its first letters.
    fn named(&self, rows: &[Row], room: Room) -> bool {
        rows.iter().all(|row| {
            let taken = self
                .right(room)
                .saturating_add(cells(&row.flag, room.measure));
            room.width.saturating_sub(taken) >= NAMED.saturating_add(GAP)
        })
    }

    /// The name column: what the names want, as far as the numbers that are
    /// shown leave it.
    fn named_within(&mut self, rows: &[Row], name: usize, room: Room) {
        // A long name gives way before the others' words do.
        let taken = self.words().saturating_sub(self.name);
        let free = (room.width)
            .saturating_sub(self.right(room))
            .saturating_sub(GAP + LEGIBLE)
            .saturating_sub(taken);
        // And every row gives way to the widest flag, which is never cut.
        let flag = (rows.iter())
            .map(|row| cells(&row.flag, room.measure))
            .max()
            .unwrap_or(0);
        let flagged = (room.width)
            .saturating_sub(self.right(room))
            .saturating_sub(GAP)
            .saturating_sub(flag);
        self.name = name.min(free.max(WORDS)).min(flagged);
    }

    /// The columns in `form`, from what the rows need and what was held.
    fn formed(rows: &[Row], held: &Held, form: u8, room: Room) -> Self {
        let mut widths = held.numbers;
        if form >= WORDLESS {
            let [_, _, used] = &mut widths;
            let bare_max = rows
                .iter()
                .filter_map(|row| row.numbers.get(2)?.as_deref())
                .map(|text| cells(super::bare(text), room.measure))
                .max()
                .unwrap_or(0);
            *used = (*used)
                .saturating_sub(cells(" tokens", room.measure))
                .max(bare_max);
        }
        if form >= UNCOUNTED && room.width < COUNTED {
            let [requests, _, used] = &mut widths;
            if *requests > 0 {
                *requests = 0;
            } else if !rows.is_empty()
                && rows
                    .iter()
                    .all(|r| r.numbers[2].as_deref().is_none_or(|t| t.contains("line")))
            {
                // Task rows have no request count: drop line count at very narrow widths, keeping age.
                *used = 0;
            }
        }
        let providers = form >= PROVIDERS;
        let widest = (rows.iter())
            .filter_map(|row| row.model.as_ref())
            .map(|named| cells(&named.elsewhere(), room.measure))
            .max()
            .unwrap_or(0);
        let model = match () {
            () if form >= COLUMNLESS => 0,
            () if providers => widest.min(model::MOST),
            () => held.cut.map_or(held.model, |cut| cut.min(held.model)),
        };
        let mut columns = Columns {
            name: held.name,
            model,
            providers,
            widths,
            word: form < WORDLESS,
        };
        columns.named_within(rows, held.name, room);
        columns
    }

    /// Take what `rows`, every agent's of the turn, need into `held`, then
    /// the first form that leaves their words readable. `folded` is the
    /// count line's tokens.
    pub(super) fn fitted(rows: &[Row], folded: Option<&str>, held: &mut Held, room: Room) -> Self {
        if held.width != room.width {
            *held = Held {
                width: room.width,
                ..Held::default()
            };
        }
        for (at, width) in held.numbers.iter_mut().enumerate() {
            *width = (rows.iter())
                .filter_map(|row| row.numbers.get(at)?.as_deref())
                .chain(folded.filter(|_| at == 2))
                .map(|text| cells(text, room.measure))
                .fold(*width, usize::max);
        }
        for row in rows {
            held.name = held
                .name
                .max(cells(&row.left.text, room.measure).saturating_add(1));
            if let Some(named) = &row.model {
                let whole = cells(&named.cut(usize::MAX, room), room.measure);
                held.model = held.model.max(whole.min(model::MOST));
            }
        }
        held.name = held.name.max(WORDS);
        let mut columns = Columns::formed(rows, held, held.form, room);
        // The id is cut before anything else gives way.
        if held.form == 0 && columns.model > 0 {
            let cut = (columns.model)
                .saturating_sub(columns.short(rows, room))
                .max(model::LEAST.min(columns.model));
            if cut < columns.model {
                held.cut = Some(cut);
                columns = Columns::formed(rows, held, 0, room);
            }
        }
        while held.form < UNCOUNTED && columns.short(rows, room) > 0 {
            held.form = held.form.saturating_add(1);
            columns = Columns::formed(rows, held, held.form, room);
        }
        for at in 0..3 {
            if !columns.named(rows, room)
                && let Some(width) = columns.widths.get_mut(at)
            {
                *width = 0;
            }
        }
        // A number that went leaves the names its place.
        columns.named_within(rows, held.name, room);
        columns
    }
}
