//! The Session tab: the main agent's context, a table of what each agent
//! used, and the sign-in.
//!
//! A number is never cut. A narrow table drops the cached column and the
//! word `tokens` from its headings, then closes its gaps, then cuts the
//! agents' names.
use super::{About, MARGIN, PLAN, SignIn, WIDE, cells, ended, spaces};
use crate::{
    layout::{self, Room},
    line::{Line, Tone},
    live,
    models::tokens,
    scene::{AgentRow, Scene},
    status::percent,
};
use writfold_harness::{
    event::{Spent, Used},
    id::AgentId,
};

/// The cells of the context meter, and under [`WIDE`] columns.
const METER: (usize, usize) = (24, 12);
/// The most of an agent's name a table keeps.
const NAME: usize = 36;
/// The cells between two columns where there is room.
const GAP: usize = 4;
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
    let mut line = Line::new(Tone::Plain, spaces(MARGIN));
    line.push(Tone::Strong, title);
    ended(line, right, room)
}

/// `text` wrapped by word under the margin.
pub(super) fn said(out: &mut Vec<Line>, tone: Tone, text: &str, room: Room) {
    let width = room.width.saturating_sub(MARGIN.saturating_mul(2));
    for (joins, row) in layout::joined(text, width, room.measure) {
        let mut line = Line::new(Tone::Plain, spaces(MARGIN));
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
    let mut line = Line::new(Tone::Plain, spaces(MARGIN));
    line.push(Tone::Amber, &"▰".repeat(full));
    line.push(Tone::Faint, &"▱".repeat(size.saturating_sub(full)));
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
    let after = cells(&line.text, room)
        .saturating_add(3)
        .saturating_add(cells(&held, room));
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
    /// Requests, tokens in, of them cached, tokens out.
    numbers: [String; 4],
    /// A count shown here that the provider did not report.
    short_of: bool,
}

/// The sums of what was reported; a count nothing reported stays none.
fn summed(asked: &[&AgentRow]) -> Spent {
    let mut sum = Spent::default();
    for row in asked {
        sum.requests = sum.requests.saturating_add(row.spent.requests);
        sum.add(row.spent.used);
    }
    sum
}

/// The share of the input that was read from the cache, in whole percents:
/// shown only where the provider reported both counts. Neither `100%` nor
/// `0%` is said of a count that is not all or nothing.
fn share(used: Used) -> Option<u64> {
    let (input, cached) = (used.input.filter(|input| *input > 0)?, used.cached?);
    let percents = cached
        .saturating_mul(100)
        .saturating_add(input.div_euclid(2))
        .checked_div(input)?;
    Some(match () {
        () if cached == 0 => 0,
        () if cached >= input => 100,
        () => percents.clamp(1, 99),
    })
}

/// `whole` is false for a sum that lacks some response's cached count: a
/// share of it would read low.
fn entry(name: (String, Tone), spent: &Spent, cached: bool, whole: bool) -> Entry {
    let used = spent.used;
    let number = |count: Option<u64>| count.map_or_else(String::new, short);
    let requests = match spent.granted {
        Some(granted) => format!("{} of {granted}", spent.requests),
        None => spent.requests.to_string(),
    };
    let missing =
        used.input.is_none() || used.output.is_none() || (cached && used.cached.is_none());
    Entry {
        name,
        numbers: [
            requests,
            number(used.input),
            match share(used).filter(|_| whole) {
                Some(share) => format!("{} ({share}%)", number(used.cached)),
                None => number(used.cached),
            },
            number(used.output),
        ],
        short_of: missing,
    }
}

/// The columns as laid: the name's width, each number column's (zero for
/// one that is dropped) and the gap before each.
struct Columns {
    name: usize,
    numbers: [usize; 4],
    gap: usize,
    heads: [&'static str; 4],
}

impl Columns {
    fn width(&self) -> usize {
        let shown = self.numbers.iter().filter(|width| **width > 0);
        let numbers = shown.map(|width| width.saturating_add(self.gap));
        MARGIN
            .saturating_add(self.name)
            .saturating_add(numbers.sum())
    }

    fn fitted(entries: &[Entry], room: Room) -> Self {
        let wide = room.width >= WIDE;
        let heads = if wide {
            ["requests", "tokens in", "of them cached", "tokens out"]
        } else {
            ["requests", "in", "", "out"]
        };
        let widest = |at: usize| {
            let head = heads.get(at).map_or(0, |head| cells(head, room));
            if head == 0 {
                return 0;
            }
            (entries.iter())
                .filter_map(|entry| entry.numbers.get(at))
                .map(|number| cells(number, room))
                .fold(head, usize::max)
        };
        let name = (entries.iter())
            .map(|entry| cells(&entry.name.0, room))
            .fold(cells("reported", room), usize::max)
            .min(NAME);
        let mut columns = Columns {
            name,
            numbers: [widest(0), widest(1), widest(2), widest(3)],
            gap: GAP,
            heads,
        };
        while columns.width() > room.width && columns.gap > 1 {
            columns.gap = columns.gap.saturating_sub(1);
        }
        let over = columns.width().saturating_sub(room.width);
        columns.name = columns.name.saturating_sub(over).max(2);
        columns
    }

    /// `name` cut with `…` to the name column, and filled to it.
    fn named(&self, name: &str, room: Room) -> String {
        let mut text = layout::fit(
            name,
            Room {
                width: self.name,
                ..room
            },
        );
        let blank = self.name.saturating_sub(cells(&text, room));
        text.push_str(&spaces(blank));
        text
    }

    /// One row: the name, then each number at the right of its column.
    fn line(&self, name: (&str, Tone), numbers: [(&str, Tone); 4], room: Room) -> Line {
        let mut line = Line::new(Tone::Plain, spaces(MARGIN));
        line.push(name.1, &self.named(name.0, room));
        for (width, (text, tone)) in self.numbers.into_iter().zip(numbers) {
            if width == 0 {
                continue;
            }
            let blank = width.saturating_sub(cells(text, room));
            line.push(Tone::Plain, &spaces(blank.saturating_add(self.gap)));
            line.push(tone, text);
        }
        line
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
    let need = cells(&line.text, room)
        .saturating_add(MARGIN)
        .saturating_add(cells(UNREPORTED, room));
    if need <= room.width {
        line.push(Tone::Plain, &spaces(MARGIN));
        line.push(Tone::Dim, UNREPORTED);
        out.push(line);
    } else {
        line.truncate(line.text.trim_end().len());
        out.push(line);
        said(out, Tone::Dim, &format!("  {UNREPORTED}"), room);
    }
}

fn table(out: &mut Vec<Line>, scene: &Scene, asked: &[&AgentRow], room: Room) {
    let cached = room.width >= WIDE;
    let entries: Vec<Entry> = (asked.iter())
        .map(|row| {
            let tone = match row.parent {
                None => Tone::Strong,
                Some(_) => Tone::Amber,
            };
            let mut name = crate::decide::escape(&row.name);
            if let Some(choice) = scene.model_of(row.agent) {
                name = format!("{name}  {}", crate::scene::models::tag(choice));
            }
            entry((name, tone), &row.spent, cached, true)
        })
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
        let line = columns.line((&entry.name.0, entry.name.1), numbers, room);
        marked(out, line, entry.short_of, room);
    }
    let mut rule = Line::new(Tone::Plain, spaces(MARGIN));
    let over = columns.width().saturating_sub(MARGIN);
    rule.push(Tone::Faint, &"─".repeat(over));
    out.push(rule);
    let numbers = sum.numbers.each_ref().map(|n| (n.as_str(), Tone::Plain));
    let line = columns.line((&sum.name.0, sum.name.1), numbers, room);
    marked(out, line, false, room);
    for entry in by_model {
        let numbers = entry.numbers.each_ref().map(|n| (n.as_str(), Tone::Dim));
        let line = columns.line((&entry.name.0, entry.name.1), numbers, room);
        marked(out, line, entry.short_of, room);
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
        Some(SignIn::Key) => said(out, Tone::Dim, "OpenAI · API key", room),
        Some(SignIn::Plan { page }) => {
            let how = format!("OpenAI · {PLAN}");
            let whole = format!("{how} · see and limit its use at {page}");
            let width = room.width.saturating_sub(MARGIN.saturating_mul(2));
            if cells(&whole, room) <= width {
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
