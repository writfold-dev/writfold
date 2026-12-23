//! The record by model (#884): the Models tab, and the short list the
//! Overview has. A share is of the tokens summed over the whole record.
use super::{
    MARGIN, WIDE, cells, date,
    days::grouped,
    past::{ByModel, Past, Record, nothing},
    session::{heading, lit, said, short},
    spaces,
};
use crate::{
    layout::{self, Room},
    line::{Line, Tone},
};

/// The cells of a share's meter, and under [`WIDE`] columns.
const METER: (usize, usize) = (16, 8);
/// The most of a model's name a table keeps.
const NAME: usize = 24;

/// The models, the one with the most tokens first.
pub(super) fn largest(past: &Past) -> Vec<&ByModel> {
    let mut all: Vec<&ByModel> = past.models.iter().collect();
    all.sort_by(|a, b| b.tokens().cmp(&a.tokens()).then(a.name.cmp(&b.name)));
    all
}

/// Each model's percentage of their total. The whole percents left over go
/// to the largest remainders, so that they sum to 100.
pub(super) fn shares(tokens: &[u64]) -> Vec<u64> {
    let total: u128 = tokens.iter().map(|n| u128::from(*n)).sum();
    if total == 0 {
        return vec![0; tokens.len()];
    }
    // A u64 by 100 fits in a u128, and `total` is not 0 here.
    let exact: Vec<u128> = (tokens.iter())
        .map(|n| u128::from(*n).saturating_mul(100))
        .collect();
    let mut out: Vec<u64> = (exact.iter())
        .map(|n| u64::try_from(n.checked_div(total).unwrap_or(0)).unwrap_or(0))
        .collect();
    let mut order: Vec<usize> = (0..tokens.len()).collect();
    order.sort_by_key(|at| std::cmp::Reverse(exact.get(*at).map(|n| n.checked_rem(total))));
    let given: u64 = out.iter().sum();
    let left = usize::try_from(100_u64.saturating_sub(given)).unwrap_or(0);
    for at in order.into_iter().take(left) {
        if let Some(share) = out.get_mut(at) {
            *share = share.saturating_add(1);
        }
    }
    out
}

/// `text` cut with `…` to `width` cells and filled to them.
pub(super) fn padded(text: &str, width: usize, room: Room) -> String {
    let mut out = layout::fit(text, Room { width, ..room });
    let blank = width.saturating_sub(cells(&out, room));
    out.push_str(&spaces(blank));
    out
}

fn right(text: &str, width: usize, room: Room) -> String {
    format!("{}{text}", spaces(width.saturating_sub(cells(text, room))))
}

/// A column of the table: its heading and each row's number.
struct Column {
    head: &'static str,
    of: fn(&ByModel) -> String,
}

fn columns(width: usize) -> Vec<Column> {
    fn column(head: &'static str, of: fn(&ByModel) -> String) -> Column {
        Column { head, of }
    }
    let mut all = vec![
        column("tokens", |m| short(m.tokens())),
        column("requests", |m| grouped(m.requests)),
        column("days", |m| m.days.to_string()),
        column("in", |m| short(m.input)),
        column("cached", |m| short(m.cached)),
        column("out", |m| short(m.output)),
    ];
    if width < WIDE {
        all.truncate(3);
    }
    all
}

/// The table's rows without the margin, no wider than `room`: days go when
/// the numbers leave the names no room.
fn table(past: &Past, room: Room) -> Vec<Line> {
    let models = largest(past);
    let shares = shares(&models.iter().map(|m| m.tokens()).collect::<Vec<_>>());
    let meter = if room.width >= WIDE { METER.0 } else { METER.1 };
    let mut columns = columns(room.width);
    let width = |column: &Column| {
        (models.iter())
            .map(|m| cells(&(column.of)(m), room))
            .fold(cells(column.head, room), usize::max)
    };
    // The cells of one table's row: no sum below saturates.
    let numbers = |columns: &[Column]| -> usize {
        (columns.iter())
            .map(|c| width(c).saturating_add(MARGIN))
            .sum()
    };
    let fixed = meter
        .saturating_add(MARGIN.saturating_mul(3))
        .saturating_add(4);
    let longest = (models.iter())
        .map(|m| cells(&crate::decide::escape(&m.name), room))
        .fold(cells("model", room), usize::max)
        .min(NAME);
    while columns.len() > 1
        && (fixed.saturating_add(numbers(&columns))).saturating_add(longest.min(12)) > room.width
    {
        columns.pop();
    }
    let taken = fixed.saturating_add(numbers(&columns));
    let name = longest.min(room.width.saturating_sub(taken).max(5));
    let mut head = Line::new(Tone::Dim, padded("model", name, room));
    head.push(
        Tone::Dim,
        &format!("  {}", padded("share", meter.saturating_add(6), room)),
    );
    for column in &columns {
        head.push(
            Tone::Dim,
            &format!("  {}", right(column.head, width(column), room)),
        );
    }
    let mut out = vec![head];
    for (model, share) in models.iter().zip(shares) {
        let named = padded(&crate::decide::escape(&model.name), name, room);
        let mut line = Line::new(Tone::Strong, named);
        let full = lit(
            model.tokens(),
            models.iter().map(|m| m.tokens()).sum(),
            meter,
        );
        line.push(Tone::Plain, "  ");
        line.push(Tone::Amber, &"▰".repeat(full));
        line.push(Tone::Faint, &"▱".repeat(meter.saturating_sub(full)));
        line.push(Tone::Plain, "  ");
        line.push(Tone::Strong, &right(&format!("{share}%"), 4, room));
        for column in &columns {
            let number = right(&(column.of)(model), width(column), room);
            line.push(Tone::Plain, &format!("  {number}"));
        }
        out.push(line);
    }
    out
}

/// One fact of the record: its label, and what it says, wrapped beside it.
fn fact(out: &mut Vec<Line>, label: &str, text: &str, room: Room) {
    const LABEL: usize = 14;
    let width = room.width.saturating_sub(MARGIN * 2 + LABEL).max(10);
    for (at, (joins, row)) in layout::joined(text, width, room.measure).iter().enumerate() {
        let label = if at == 0 { label } else { "" };
        let mut line = Line::new(Tone::Plain, spaces(MARGIN));
        line.push(Tone::Dim, &format!("{label:<LABEL$}{row}"));
        // A row that goes on is under its text, not under the label.
        let chrome = if at == 0 { MARGIN } else { MARGIN + LABEL };
        out.push(line.laid(chrome, *joins));
    }
}

fn about_the_record(out: &mut Vec<Line>, past: &Past, room: Room) {
    out.push(heading("The record", &[], room));
    let requests = match past.unreported {
        1 => "1 request".to_owned(),
        n => format!("{n} requests"),
    };
    let missed = format!("{requests} whose usage the provider did not report");
    fact(out, "not counted", &missed, room);
    if past.torn > 0 {
        let lines = if past.torn == 1 { "line" } else { "lines" };
        let cut = format!("{} cut {lines} that could not be read", past.torn);
        fact(out, "skipped", &cut, room);
    }
    let kept = crate::decide::escape(&past.kept);
    let holds = format!("{kept} · the day, the model and numbers, and nothing else");
    fact(out, "kept in", &holds, room);
    let began = past.first.map(date::long).unwrap_or_default();
    let off = format!("{began} · turn it off with [usage] record = false");
    fact(out, "began", &off, room);
}

/// The Models tab.
pub(super) fn rows(record: &Record, room: Room) -> Vec<Line> {
    let mut out = vec![Line::new(Tone::Plain, "")];
    let by = ["tokens the provider reported".to_owned()];
    out.push(heading("By model", &by, room));
    let Record::Read(past) = record else {
        let why = nothing(record).unwrap_or_default();
        said(&mut out, Tone::Dim, &why, room);
        return out;
    };
    if let Some(why) = nothing(record) {
        said(&mut out, Tone::Dim, &why, room);
        return out;
    }
    let inner = Room {
        width: room.width.saturating_sub(MARGIN * 2),
        ..room
    };
    for row in table(past, inner) {
        let mut line = Line::new(Tone::Plain, spaces(MARGIN));
        row.runs().for_each(|(tone, text)| line.push(tone, text));
        out.push(line);
    }
    out.push(Line::new(Tone::Plain, ""));
    about_the_record(&mut out, past, room);
    out
}
