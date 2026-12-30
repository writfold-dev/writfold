//! The Session tab: the main agent's context, a table of what each agent
//! used, and the sign-in.
//!
//! A number is never cut. A narrow table drops the cached column and the
//! word `tokens` from its headings, then closes its gaps, then cuts the
//! agents' names.
use super::{About, MARGIN, PLAN, SignIn, WIDE, ended};
use crate::cells::{Room, cells, joined};
use crate::rows::model::Named;
use crate::{
    line::{Line, Tone},
    live,
    models::tokens,
    scene::{AgentRow, Scene},
    status::percent,
};
mod columns;
use columns::Columns;
use writfold_harness::{
    event::{Spent, Used},
    id::AgentId,
};

/// The cells of the context meter, and under [`WIDE`] columns.
const METER: (usize, usize) = (24, 12);
const NONE_YET: &str = "no request yet this session";
const UNREPORTED: &str = "not reported";

/// `41.2k`: as an agent's row says it, without the word.
pub(super) fn short(count: u64) -> String {
    live::tokens(count).trim_end_matches(" tokens").to_owned()
}

pub(super) fn rows(scene: &Scene, about: &About, room: Room) -> Vec<Line> {
    let asked: Vec<&AgentRow> = (scene.agents.iter())
        .filter(|row| row.spent.requests > 0)
        .collect();
    let blank = || Line::new(Tone::Plain, "");
    let mut out = vec![blank()];
    context(&mut out, scene, about, (asked.is_empty(), room));
    out.push(blank());
    let by = [
        "requests and tokens, as the provider reported them",
        "as the provider reported it",
    ];
    out.push(heading("This session", &by.map(str::to_owned), room));
    table(&mut out, scene, &asked, room);
    out.push(blank());
    sign_in(&mut out, about, room);
    out
}

pub(super) fn heading(title: &str, right: &[String], room: Room) -> Line {
    let mut line = Line::new(Tone::Plain, " ".repeat(MARGIN));
    line.push(Tone::Strong, title);
    ended(line, right, room)
}

/// `text` wrapped by word under the margin.
pub(super) fn said(out: &mut Vec<Line>, tone: Tone, text: &str, room: Room) {
    let width = room.width.saturating_sub(MARGIN.saturating_mul(2));
    for (joins, row) in joined(text, width, room.measure) {
        let mut line = Line::new(Tone::Plain, " ".repeat(MARGIN));
        line.push(tone, &row);
        out.push(line.laid(MARGIN, joins));
    }
}

/// The cells lit of `cells` for `used` of `window`: none only at nothing,
/// all only at the whole window.
pub(super) fn lit(used: u64, window: u64, cells: usize) -> usize {
    if used == 0 {
        return 0;
    }
    if used >= window {
        return cells;
    }
    let wide = |count: usize| u128::try_from(count).unwrap_or(u128::MAX);
    let part = u128::from(used)
        .saturating_mul(wide(cells))
        .div_ceil(u128::from(window.max(1)));
    usize::try_from(part)
        .unwrap_or(cells)
        .clamp(1, cells.saturating_sub(1).max(1))
}

fn context(out: &mut Vec<Line>, scene: &Scene, about: &About, (none, room): (bool, Room)) {
    let root = (scene.agents.iter()).find(|row| row.agent == AgentId::MAIN);
    let name = crate::decide::escape(root.map_or("main", |row| row.name.as_str()));
    let model = about.model.as_deref().map(crate::decide::escape);
    let window = about.window.map(tokens);
    let right: Vec<String> = match (&model, &window) {
        (Some(model), Some(window)) => vec![
            format!("{name} · {model} · a window of {window} tokens"),
            format!("{name} · a window of {window}"),
            name,
        ],
        (Some(model), None) => vec![format!("{name} · {model}"), name],
        (None, _) => vec![name],
    };
    out.push(heading("Context", &right, room));
    if none {
        return said(out, Tone::Dim, NONE_YET, room);
    }
    let cut = (about.cut_at > 0).then(|| format!("a cut is due at {}", tokens(about.cut_at)));
    let joined = |first: String| {
        let parts: Vec<String> = std::iter::once(first).chain(cut.clone()).collect();
        parts.join(" · ")
    };
    let Some(used) = scene.context(AgentId::MAIN) else {
        let unknown = "its size is not known until a response reports it";
        return said(out, Tone::Dim, &joined(unknown.to_owned()), room);
    };
    let Some(window) = about.window else {
        let held = format!("{} · window not known for this model", live::tokens(used));
        return said(out, Tone::Dim, &joined(held), room);
    };
    let wide = room.width >= WIDE;
    let size = if wide { METER.0 } else { METER.1 };
    let full = lit(used, window, size);
    let mut line = Line::new(Tone::Plain, " ".repeat(MARGIN));
    line.push(Tone::Amber, &"▪".repeat(full));
    line.push(Tone::Faint, &"▫".repeat(size.saturating_sub(full)));
    if let Some(share) = percent(used, window) {
        line.push(Tone::Plain, "  ");
        line.push(Tone::Strong, &format!("{share}%"));
        line.push(Tone::Dim, " used");
    }
    let held = if wide {
        live::tokens(used)
    } else {
        short(used)
    };
    let held = joined(held);
    let after = cells(&line.text, room.measure)
        .saturating_add(3)
        .saturating_add(cells(&held, room.measure));
    if after <= room.width {
        line.push(Tone::Plain, "   ");
        line.push(Tone::Dim, &held);
        out.push(line);
    } else {
        out.push(line);
        said(out, Tone::Dim, &held, room);
    }
}

/// One row of the table before its cells have a column.
struct Entry {
    name: (String, Tone),
    /// The model: main's, or a child's that differs from it.
    model: Option<Named>,
    /// Requests, tokens in, of them cached, tokens out.
    numbers: [String; 4],
    /// A count shown here that the provider did not report.
    short_of: bool,
    /// What its row says beside the counts, on a row under it.
    sent: Option<String>,
}

/// What a budget has been spent by, and what failed: a budget is spent by
/// requests sent, whatever came of them (#1693). None where there is neither.
pub(super) fn sent(spent: &Spent) -> Option<String> {
    let budget = (spent.granted).map(|granted| format!("{} of {granted} sent", spent.requests));
    let failed = (spent.failed > 0).then(|| format!("{} failed", spent.failed));
    let said: Vec<String> = budget.into_iter().chain(failed).collect();
    (!said.is_empty()).then(|| said.join(" · "))
}

/// The sums of what was reported; a count nothing reported stays none.
fn summed(asked: &[&AgentRow]) -> Spent {
    let mut sum = Spent::default();
    for row in asked {
        sum.sum_in(row.spent);
    }
    sum
}

/// The share of the input that was read from the cache, in whole percents:
/// shown only where the provider reported both counts.
fn share(used: Used) -> Option<u64> {
    let (input, cached) = (used.input.filter(|input| *input > 0)?, used.cached?);
    Some(super::windows::percents(cached.min(input), input))
}

/// `whole` is false for a sum that lacks some response's cached count: a
/// share of it would read low.
fn entry(name: (String, Tone), spent: &Spent, cached: bool, whole: bool) -> Entry {
    let used = spent.used;
    let number = |count: Option<u64>| count.map_or_else(String::new, short);
    let missing =
        used.input.is_none() || used.output.is_none() || (cached && used.cached.is_none());
    Entry {
        name,
        model: None,
        numbers: [
            spent.answered.to_string(),
            number(used.input),
            match share(used).filter(|_| whole) {
                Some(share) => format!("{} ({share}%)", number(used.cached)),
                None => number(used.cached),
            },
            number(used.output),
        ],
        short_of: missing,
        sent: sent(spent),
    }
}

/// A row, ending `not reported` where a count is missing: after the last
/// column, or on a row of its own where it does not fit.
fn marked(out: &mut Vec<Line>, mut line: Line, short_of: bool, room: Room) {
    if !short_of {
        line.truncate(line.text.trim_end().len());
        out.push(line);
        return;
    }
    let need = cells(&line.text, room.measure)
        .saturating_add(MARGIN)
        .saturating_add(cells(UNREPORTED, room.measure));
    if need <= room.width {
        line.push(Tone::Plain, &" ".repeat(MARGIN));
        line.push(Tone::Dim, UNREPORTED);
        out.push(line);
    } else {
        line.truncate(line.text.trim_end().len());
        out.push(line);
        said(out, Tone::Dim, &format!("  {UNREPORTED}"), room);
    }
}

fn under(out: &mut Vec<Line>, entry: &Entry, room: Room) {
    if let Some(sent) = &entry.sent {
        said(out, Tone::Dim, &format!("  {sent}"), room);
    }
}

fn agent_entry(scene: &Scene, row: &AgentRow, cached: bool) -> Entry {
    let tone = match row.parent {
        None => Tone::Strong,
        Some(_) => Tone::Amber,
    };
    let name = crate::decide::escape(&row.name);
    let mut item = Entry {
        model: Named::recorded(scene, row.agent),
        ..entry((name, tone), &row.spent, cached, true)
    };
    if row.parent.is_some()
        && let Some(first) = row.first_input
    {
        let note = match row.spent.used.input.filter(|_| row.spent.answered > 1) {
            Some(total) => format!(
                "first {} · later {} in",
                short(first),
                short(total.saturating_sub(first))
            ),
            None => format!("first {} in", short(first)),
        };
        item.sent = Some(match item.sent {
            Some(prev) => format!("{prev} · {note}"),
            None => note,
        });
    }
    item
}

fn table(out: &mut Vec<Line>, scene: &Scene, asked: &[&AgentRow], room: Room) {
    let cached = room.width >= WIDE;
    let entries: Vec<Entry> = asked
        .iter()
        .map(|row| agent_entry(scene, row, cached))
        .collect();
    let whole =
        (asked.iter()).all(|row| row.spent.used.input.is_none() || row.spent.used.cached.is_some());
    let sum = entry(
        ("reported".to_owned(), Tone::Dim),
        &summed(asked),
        cached,
        whole,
    );
    // A plan's limits are counted per model (#877, #961).
    let by_model: Vec<Entry> = (scene.by_model.iter())
        .map(|(id, spent)| {
            let name = format!("on {}", crate::decide::escape(id));
            entry((name, Tone::Dim), spent, cached, true)
        })
        .collect();
    let several = by_model.len() > 1;
    let mut all = entries;
    all.extend(by_model.into_iter().filter(|_| several));
    let per_model = all.len().saturating_sub(asked.len());
    all.push(sum);
    let columns = Columns::fitted(&all, room);
    let heads = columns.heads.map(|head| (head, Tone::Dim));
    out.push(columns.line(("agent", Tone::Dim), heads, room));
    let Some((sum, entries)) = all.split_last().filter(|_| !asked.is_empty()) else {
        return said(out, Tone::Dim, NONE_YET, room);
    };
    let (entries, by_model) = entries.split_at(entries.len().saturating_sub(per_model));
    for entry in entries {
        let numbers = entry.numbers.each_ref().map(|n| (n.as_str(), Tone::Plain));
        let name = (entry.name.0.as_str(), entry.name.1);
        let line = columns.row(name, entry.model.as_ref(), numbers, room);
        marked(out, line, entry.short_of, room);
        under(out, entry, room);
    }
    let mut rule = Line::new(Tone::Plain, " ".repeat(MARGIN));
    let over = columns.width().saturating_sub(MARGIN);
    rule.push(Tone::Faint, &"─".repeat(over));
    out.push(rule);
    let numbers = sum.numbers.each_ref().map(|n| (n.as_str(), Tone::Plain));
    let line = columns.line((&sum.name.0, sum.name.1), numbers, room);
    marked(out, line, false, room);
    under(out, sum, room);
    for entry in by_model {
        let numbers = entry.numbers.each_ref().map(|n| (n.as_str(), Tone::Dim));
        let line = columns.line((&entry.name.0, entry.name.1), numbers, room);
        marked(out, line, entry.short_of, room);
        under(out, entry, room);
    }
    if let Some(written) = summed(asked).used.written {
        let text = format!(
            "{} of the tokens in were written to the cache",
            short(written)
        );
        said(out, Tone::Dim, &text, room);
    }
}

fn sign_in(out: &mut Vec<Line>, about: &About, room: Room) {
    out.push(heading("Sign-in", &[], room));
    match &about.sign_in {
        None => said(out, Tone::Dim, "not signed in · /login", room),
        Some(SignIn::Key) => {
            let how = format!("{} · API key", about.provider);
            said(out, Tone::Dim, &how, room);
        }
        Some(SignIn::Plan { page }) => {
            let how = format!("{} · {PLAN}", about.provider);
            let whole = format!("{how} · see and limit its use at {page}");
            let width = room.width.saturating_sub(MARGIN.saturating_mul(2));
            if cells(&whole, room.measure) <= width {
                said(out, Tone::Dim, &whole, room);
            } else {
                said(out, Tone::Dim, &how, room);
                said(out, Tone::Dim, page, room);
            }
        }
    }
    if let Some((name, request, words)) = &about.refused {
        let text = format!("✗ request {request} of {name} was refused: {words}");
        said(out, Tone::Bad, &crate::decide::escape(&text), room);
    }
    if let Some(why) = &about.unrecorded {
        let text = format!("days  not recorded: {why}");
        said(out, Tone::Warn, &crate::decide::escape(&text), room);
    }
}
