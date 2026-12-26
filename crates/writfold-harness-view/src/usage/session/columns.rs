//! The columns of the Session tab's table: the agent's name, the model of
//! main and of each child that differs from it (#1130), then the numbers.
use super::{
    super::{MARGIN, WIDE},
    Entry,
};
use crate::cells::{Room, cells, fit};
use crate::{
    line::{Line, Tone},
    rows::model::{self, Named},
};

/// The most of an agent's name a table keeps.
const NAME: usize = 36;
/// The cells before the model column.
const AFTER: usize = 2;
/// The cells between two columns where there is room.
const GAP: usize = 4;

/// The columns as laid: the name's width, each number column's (zero for
/// one that is dropped) and the gap before each.
pub(super) struct Columns {
    name: usize,
    /// The model column's width; 0 without one.
    model: usize,
    /// It shows providers alone.
    providers: bool,
    numbers: [usize; 4],
    gap: usize,
    pub(super) heads: [&'static str; 4],
}

impl Columns {
    pub(super) fn width(&self) -> usize {
        let shown = self.numbers.iter().filter(|width| **width > 0);
        let numbers = shown.map(|width| width.saturating_add(self.gap));
        let model = match self.model {
            0 => 0,
            model => model.saturating_add(AFTER),
        };
        MARGIN
            .saturating_add(self.name)
            .saturating_add(model)
            .saturating_add(numbers.sum())
    }

    pub(super) fn fitted(entries: &[Entry], room: Room) -> Self {
        let wide = room.width >= WIDE;
        let heads = if wide {
            ["requests", "tokens in", "of them cached", "tokens out"]
        } else {
            ["requests", "in", "", "out"]
        };
        let widest = |at: usize| {
            let head = heads.get(at).map_or(0, |head| cells(head, room.measure));
            if head == 0 {
                return 0;
            }
            (entries.iter())
                .filter_map(|entry| entry.numbers.get(at))
                .map(|number| cells(number, room.measure))
                .fold(head, usize::max)
        };
        let name = (entries.iter())
            .map(|entry| cells(&entry.name.0, room.measure))
            .fold(cells("reported", room.measure), usize::max)
            .min(NAME);
        let model_width = |said: &dyn Fn(&Named) -> String| {
            (entries.iter())
                .filter_map(|entry| entry.model.as_ref())
                .map(|named| cells(&said(named), room.measure))
                .max()
                .unwrap_or(0)
                .min(model::MOST)
        };
        let mut columns = Columns {
            model: model_width(&|named| named.cut(usize::MAX, room)),
            providers: false,
            name,
            numbers: [widest(0), widest(1), widest(2), widest(3)],
            gap: GAP,
            heads,
        };
        while columns.width() > room.width && columns.gap > 1 {
            columns.gap = columns.gap.saturating_sub(1);
        }
        // The model gives way as on the agent rows: the end of its id, then
        // the provider alone, then the column.
        let over = |columns: &Columns| columns.width().saturating_sub(room.width);
        let cut = columns.model.saturating_sub(over(&columns));
        columns.model = cut.max(model::LEAST.min(columns.model));
        if over(&columns) > 0 {
            columns.providers = true;
            columns.model = model_width(&Named::elsewhere);
        }
        if over(&columns) > 0 {
            columns.model = 0;
        }
        let over = over(&columns);
        columns.name = columns.name.saturating_sub(over).max(2);
        columns
    }

    /// `name` cut with `…` to the name column, and filled to it.
    pub(super) fn named(&self, name: &str, room: Room) -> String {
        let mut text = fit(
            name,
            Room {
                width: self.name,
                ..room
            },
        );
        let blank = self.name.saturating_sub(cells(&text, room.measure));
        text.push_str(&" ".repeat(blank));
        text
    }

    /// One row: the name, then each number at the right of its column.
    pub(super) fn line(&self, name: (&str, Tone), numbers: [(&str, Tone); 4], room: Room) -> Line {
        self.row(name, None, numbers, room)
    }

    /// [`Columns::line`] with a model in its column.
    pub(super) fn row(
        &self,
        name: (&str, Tone),
        model: Option<&Named>,
        numbers: [(&str, Tone); 4],
        room: Room,
    ) -> Line {
        let mut line = Line::new(Tone::Plain, " ".repeat(MARGIN));
        line.push(name.1, &self.named(name.0, room));
        if self.model > 0 {
            let text = model.map_or_else(String::new, |named| match self.providers {
                true => named.elsewhere(),
                false => named.cut(self.model, room),
            });
            line.push(Tone::Plain, &" ".repeat(AFTER));
            line.push(Tone::Dim, &text);
            let blank = self.model.saturating_sub(cells(&text, room.measure));
            line.push(Tone::Plain, &" ".repeat(blank));
        }
        for (width, (text, tone)) in self.numbers.into_iter().zip(numbers) {
            if width == 0 {
                continue;
            }
            let blank = width.saturating_sub(cells(text, room.measure));
            line.push(Tone::Plain, &" ".repeat(blank.saturating_add(self.gap)));
            line.push(tone, text);
        }
        line
    }
}
