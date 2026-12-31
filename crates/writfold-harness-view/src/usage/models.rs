//! The record by model (#884): the Models tab, and the short list the
//! Overview has. A share is of the tokens summed over the whole record.
use super::{
    MARGIN, WIDE, date,
    days::grouped,
    past::{ByModel, Past, Record, nothing},
    session::{heading, lit, said, short},
};
use crate::cells::{Room, cells, fit, joined, pad};
use crate::line::{Line, Tone};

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

/// Whether the record spans more than one provider (#1126).
pub(super) fn is_multi_provider(past: &Past) -> bool {
    let mut seen: Vec<&str> = Vec::new();
    for m in &past.models {
        let p = m.provider_key();
        if !p.is_empty() && !seen.contains(&p) {
            seen.push(p);
            if seen.len() > 1 {
                return true;
            }
        }
    }
    false
}

/// Group models by provider, ordered by each provider's summed tokens
/// descending; each group's sum equals the exact sum of its models (#1126).
pub(super) fn by_provider(past: &Past) -> Vec<(String, ByModel, Vec<&ByModel>)> {
    let mut by_prov: std::collections::BTreeMap<String, Vec<&ByModel>> =
        std::collections::BTreeMap::new();
    for m in &past.models {
        by_prov
            .entry(m.provider_key().to_owned())
            .or_default()
            .push(m);
    }
    let mut groups: Vec<(String, ByModel, Vec<&ByModel>)> = by_prov
        .into_iter()
        .map(|(prov, mut models)| {
            models.sort_by(|a, b| {
                b.tokens()
                    .cmp(&a.tokens())
                    .then(a.full_name().cmp(&b.full_name()))
            });
            let mut sum = ByModel {
                provider: prov.clone(),
                name: prov.clone(),
                ..ByModel::default()
            };
            for m in &models {
                sum.requests = sum.requests.saturating_add(m.requests);
                sum.days = sum.days.saturating_add(m.days);
                sum.input = sum.input.saturating_add(m.input);
                sum.cached = sum.cached.saturating_add(m.cached);
                sum.output = sum.output.saturating_add(m.output);
            }
            (prov, sum, models)
        })
        .collect();
    groups.sort_by(|a, b| b.1.tokens().cmp(&a.1.tokens()).then(a.0.cmp(&b.0)));
    groups
}

/// Summed usage per provider, guaranteed equal to the sum of its models (#1126).
pub fn provider_totals(past: &Past) -> Vec<(String, ByModel)> {
    by_provider(past)
        .into_iter()
        .map(|(prov, sum, _)| (prov, sum))
        .collect()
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
    pad(&fit(text, Room { width, ..room }), width, room.measure)
}

fn right(text: &str, width: usize, room: Room) -> String {
    format!(
        "{}{text}",
        " ".repeat(width.saturating_sub(cells(text, room.measure)))
    )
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
        column("answered", |m| grouped(m.requests)),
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

/// One row to draw in the Models tab table: either a provider subtotal or a model.
struct TableRow {
    label: String,
    strong: bool,
    model: ByModel,
    share: u64,
}

/// Build the ordered table rows (flat for single-provider, grouped with
/// per-provider subtotals when more than one provider has usage, #1126).
fn table_rows(past: &Past) -> (Vec<TableRow>, u64) {
    if !is_multi_provider(past) {
        let models = largest(past);
        let total: u64 = models.iter().map(|m| m.tokens()).sum();
        let shares = shares(&models.iter().map(|m| m.tokens()).collect::<Vec<_>>());
        let rows = models
            .into_iter()
            .zip(shares)
            .map(|(m, share)| TableRow {
                label: crate::decide::escape(&m.name),
                strong: true,
                model: m.clone(),
                share,
            })
            .collect();
        return (rows, total);
    }
    let groups = by_provider(past);
    let total: u64 = groups.iter().map(|(_, sum, _)| sum.tokens()).sum();
    let prov_shares = shares(
        &groups
            .iter()
            .map(|(_, sum, _)| sum.tokens())
            .collect::<Vec<_>>(),
    );
    let all_models: Vec<&ByModel> = groups
        .iter()
        .flat_map(|(_, _, ms)| ms.iter().copied())
        .collect();
    let model_shares = shares(&all_models.iter().map(|m| m.tokens()).collect::<Vec<_>>());
    let mut model_share_iter = model_shares.into_iter();
    let mut out = Vec::new();
    for ((prov, sum, models), pshare) in groups.into_iter().zip(prov_shares) {
        out.push(TableRow {
            label: crate::decide::escape(&prov),
            strong: true,
            model: sum,
            share: pshare,
        });
        for m in models {
            out.push(TableRow {
                label: format!("  {}", crate::decide::escape(&m.full_name())),
                strong: false,
                model: m.clone(),
                share: model_share_iter.next().unwrap_or(0),
            });
        }
    }
    (out, total)
}

/// The table's rows without the margin, no wider than `room`: days go when
/// the numbers leave the names no room.
fn table(past: &Past, room: Room) -> Vec<Line> {
    let (rows, total) = table_rows(past);
    let meter = if room.width >= WIDE { METER.0 } else { METER.1 };
    let mut columns = columns(room.width);
    let width = |column: &Column| {
        (rows.iter())
            .map(|r| cells(&(column.of)(&r.model), room.measure))
            .fold(cells(column.head, room.measure), usize::max)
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
    let longest = (rows.iter())
        .map(|r| cells(&r.label, room.measure))
        .fold(cells("model", room.measure), usize::max)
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
    for row in &rows {
        let named = padded(&row.label, name, room);
        let label_tone = if row.strong {
            Tone::Strong
        } else {
            Tone::Plain
        };
        let mut line = Line::new(label_tone, named);
        let full = lit(row.model.tokens(), total, meter);
        line.push(Tone::Plain, "  ");
        line.push(Tone::Amber, &"▪".repeat(full));
        line.push(Tone::Faint, &"▫".repeat(meter.saturating_sub(full)));
        line.push(Tone::Plain, "  ");
        let pct_tone = if row.strong { Tone::Strong } else { Tone::Dim };
        line.push(pct_tone, &right(&format!("{}%", row.share), 4, room));
        for column in &columns {
            let number = right(&(column.of)(&row.model), width(column), room);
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
    for (at, (joins, row)) in joined(text, width, room.measure).iter().enumerate() {
        let label = if at == 0 { label } else { "" };
        let mut line = Line::new(Tone::Plain, " ".repeat(MARGIN));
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
        let mut line = Line::new(Tone::Plain, " ".repeat(MARGIN));
        row.runs().for_each(|(tone, text)| line.push(tone, text));
        out.push(line);
    }
    out.push(Line::new(Tone::Plain, ""));
    about_the_record(&mut out, past, room);
    out
}
