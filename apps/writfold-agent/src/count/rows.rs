//! The counts as rows for a person: what one acts on first. The tables are
//! written as Markdown and laid by the harness's own layout.
use super::tally::{Request, Tally, Tool};
use writfold_harness_view::cells::{Draw, Room};
use writfold_harness_view::markdown::{self, Resume};

pub const UNRECORDED: &str = "not recorded";

/// A count of tokens or bytes as it is read: `950`, `12.4k`, `1.2M`.
fn short(count: u64) -> String {
    let tenths = |unit: u64| {
        let all = count.saturating_mul(10).saturating_add(unit / 2) / unit;
        format!("{}.{}", all / 10, all % 10)
    };
    match count {
        0..1_000 => count.to_string(),
        1_000..1_000_000 => format!("{}k", tenths(1_000)),
        _ => format!("{}M", tenths(1_000_000)),
    }
}

/// The sum of what was recorded, or none where nothing was.
pub fn sum(requests: &[&Request], of: impl Fn(&Request) -> Option<u64>) -> Option<u64> {
    let known: Vec<u64> = requests.iter().filter_map(|request| of(request)).collect();
    (!known.is_empty()).then(|| {
        known
            .iter()
            .fold(0_u64, |sum, one| sum.saturating_add(*one))
    })
}

/// The share of tokens in that came from the provider's cache, in tenths of
/// a percent, over the requests that say both.
pub fn cached(requests: &[&Request]) -> Option<u64> {
    let both: Vec<&Request> = (requests.iter().copied())
        .filter(|request| request.input.is_some() && request.cached.is_some())
        .collect();
    let input = sum(&both, |request| request.input)?;
    let cached = sum(&both, |request| request.cached)?;
    cached.saturating_mul(1_000).checked_div(input)
}

pub fn middle(sorted: &[u64], part: usize) -> Option<u64> {
    let rank = sorted.len().saturating_mul(part).div_ceil(100).max(1);
    sorted.get(rank.saturating_sub(1)).copied()
}

fn share(tenths: Option<u64>) -> String {
    tenths.map_or_else(
        || UNRECORDED.to_owned(),
        |tenths| format!("{}.{}%", tenths / 10, tenths % 10),
    )
}

fn tokens(count: Option<u64>) -> String {
    count.map_or_else(|| UNRECORDED.to_owned(), short)
}

fn many(count: usize, one: &str) -> String {
    let mark = if count == 1 { "" } else { "s" };
    format!("{count} {one}{mark}")
}

fn top(tally: &Tally) -> String {
    let all: Vec<&Request> = tally.agents.values().flatten().collect();
    let time = tally.seconds.map_or_else(
        || "time not recorded".to_owned(),
        |s| format!("{}m {}s between requests", s / 60, s % 60),
    );
    let sessions = match tally.sessions {
        1 => String::new(),
        count => format!("{} · ", many(count, "session")),
    };
    format!(
        "{sessions}{} answered · {} tokens in, {} cached · {time} · {}",
        many(all.len(), "request"),
        tokens(sum(&all, |request| request.input)),
        share(cached(&all)),
        many(tally.turns, "turn"),
    )
}

/// Which builds wrote what is counted: with several, how many sessions each.
fn versions(tally: &Tally) -> Option<String> {
    let several = tally.versions.len() > 1 && tally.sessions > 1;
    let each: Vec<String> = (tally.versions.iter())
        .map(|(version, sessions)| match several {
            true => format!("{version}: {}", many(*sessions, "session")),
            false => version.clone(),
        })
        .collect();
    (!each.is_empty()).then(|| format!("written by: {}", each.join(" · ")))
}

fn table(out: &mut Vec<String>, heads: &[&str], rows: &[Vec<String>]) {
    let line = |cells: &[String]| format!("| {} |", cells.join(" | "));
    let heads: Vec<String> = heads.iter().map(|head| (*head).to_owned()).collect();
    out.push(line(&heads));
    let rule: Vec<String> = (0..heads.len())
        .map(|at| if at == 0 { "---" } else { "---:" }.to_owned())
        .collect();
    out.push(line(&rule));
    out.extend(rows.iter().map(|cells| line(cells)));
}

fn section(out: &mut Vec<String>, title: &str) {
    out.push(String::new());
    out.push(format!("**{title}**"));
    out.push(String::new());
}

fn failures(out: &mut Vec<String>, tally: &Tally) {
    section(out, "Calls by tool");
    let mut tools: Vec<(&&str, &Tool)> = tally.tools.iter().collect();
    tools.sort_by_key(|(name, tool)| (std::cmp::Reverse(tool.failures()), **name));
    if tools.is_empty() {
        out.push("none".to_owned());
        return;
    }
    let rows: Vec<Vec<String>> = (tools.iter())
        .map(|(name, tool)| {
            vec![
                (**name).to_owned(),
                tool.calls.to_string(),
                tool.failures().to_string(),
                tool.non_zero.to_string(),
                tool.stopped.to_string(),
                tool.open.to_string(),
            ]
        })
        .collect();
    let heads = [
        "tool",
        "calls",
        "failed",
        "non-zero",
        "stopped",
        "no outcome",
    ];
    table(out, &heads, &rows);
    let classes: Vec<Vec<String>> = (tools.iter())
        .flat_map(|(name, tool)| {
            (tool.failed.iter()).map(|(class, count)| {
                vec![(*class).to_owned(), (**name).to_owned(), count.to_string()]
            })
        })
        .collect();
    if !classes.is_empty() {
        out.push(String::new());
        table(out, &["failure", "tool", "calls"], &classes);
    }
    out.push(String::new());
    match tally.sandbox_refusals {
        Some(count) => out.push(format!("the sandbox said no: {count}")),
        None => out.push("the sandbox said no: not recorded".to_owned()),
    }
}

fn questions(out: &mut Vec<String>, tally: &Tally) {
    section(out, "Questions");
    let calls: usize = tally.tools.values().map(|tool| tool.calls).sum();
    let asked: usize = tally.rights.values().map(|right| right.asked).sum();
    out.push(format!("asked {asked} times for {}", many(calls, "call")));
    if tally.rights.is_empty() {
        out.push(format!("held by a mode without asking: {UNRECORDED}"));
        return;
    }
    let rows: Vec<Vec<String>> = (tally.rights.iter())
        .map(|(name, right)| {
            let held = match tally.held_recorded {
                true => right.held.to_string(),
                false => UNRECORDED.to_owned(),
            };
            let numbers = [
                right.asked,
                right.once,
                right.session,
                right.refused,
                right.open,
            ];
            std::iter::once((*name).to_owned())
                .chain(numbers.map(|n| n.to_string()))
                .chain([held])
                .collect()
        })
        .collect();
    out.push(String::new());
    let heads = [
        "right",
        "asked",
        "once",
        "session",
        "refused",
        "open",
        "held unasked",
    ];
    table(out, &heads, &rows);
}

fn agents(out: &mut Vec<String>, tally: &Tally) {
    section(out, "Requests and tokens");
    if tally.agents.is_empty() {
        out.push("no request".to_owned());
        return;
    }
    let row = |name: String, requests: &[&Request]| {
        let mut sizes: Vec<u64> = requests.iter().filter_map(|one| one.input).collect();
        sizes.sort_unstable();
        vec![
            name,
            requests.len().to_string(),
            tokens(sum(requests, |request| request.input)),
            share(cached(requests)),
            tokens(sum(requests, |request| request.output)),
            tokens(middle(&sizes, 50)),
            tokens(sizes.last().copied()),
        ]
    };
    let mut rows: Vec<Vec<String>> = (tally.agents.iter())
        .map(|(number, requests)| {
            let name = match (number, tally.sessions) {
                (0, _) => "main".to_owned(),
                (_, 1) => format!("child {number}"),
                _ => "children".to_owned(),
            };
            row(name, &requests.iter().collect::<Vec<_>>())
        })
        .collect();
    let all: Vec<&Request> = tally.agents.values().flatten().collect();
    rows.push(row("all".to_owned(), &all));
    let heads = [
        "agent", "answered", "in", "cached", "out", "median", "largest",
    ];
    table(out, &heads, &rows);
    let summaries = all.iter().filter(|one| one.summary).count();
    if summaries > 0 {
        let word = if summaries == 1 {
            "is a cut's summary"
        } else {
            "are cuts' summaries"
        };
        out.push(format!("of them, {summaries} {word}"));
    }
    let mut first = tally.first.clone();
    first.sort_unstable();
    out.push(String::new());
    out.push(format!(
        "a session's first request, median: {} tokens in",
        tokens(middle(&first, 50))
    ));
}

fn sizes(out: &mut Vec<String>, tally: &Tally) {
    section(out, "Result sizes in bytes");
    let rows: Vec<Vec<String>> = (tally.tools.iter())
        .filter(|(_, tool)| !tool.sizes.is_empty())
        .map(|(name, tool)| {
            let mut sizes: Vec<u64> = (tool.sizes.iter())
                .map(|size| u64::try_from(*size).unwrap_or(u64::MAX))
                .collect();
            sizes.sort_unstable();
            vec![
                (*name).to_owned(),
                sizes.len().to_string(),
                tokens(middle(&sizes, 50)),
                tokens(middle(&sizes, 95)),
                tokens(sizes.last().copied()),
                tool.partial.to_string(),
            ]
        })
        .collect();
    match rows.is_empty() {
        true => out.push("no result".to_owned()),
        false => table(
            out,
            &[
                "tool",
                "results",
                "median",
                "p95",
                "largest",
                "part left out",
            ],
            &rows,
        ),
    }
}

fn ends(out: &mut Vec<String>, tally: &Tally) {
    section(out, "How turns ended");
    out.push(format!(
        "answered {} · out of requests {} · interrupted {} · failed {} · end not recorded {}",
        tally.answered, tally.out_of_requests, tally.interrupted, tally.failed, tally.unrecorded
    ));
    if tally.at_allowance > 0 {
        out.push(format!("answered, at the allowance {}", tally.at_allowance));
    }
    out.push(format!("ends a stop rule held back: {}", tally.held_back));
    out.push(format!("cuts: {}", tally.cuts.len()));
    for (dropped, kept, size) in &tally.cuts {
        out.push(format!(
            "  at {} tokens in: {dropped} items dropped, {kept} kept",
            tokens(*size)
        ));
    }
}

fn text(tally: &Tally) -> String {
    let mut out: Vec<String> = (tally.not_counted.refused.iter())
        .map(|(name, why)| format!("not read: {name}: {why}"))
        .collect();
    out.push(top(tally));
    if !tally.not_counted.refused.is_empty() {
        let all = tally
            .sessions
            .saturating_add(tally.not_counted.refused.len());
        out.push(format!("totals of {} of {all} journals", tally.sessions));
    }
    out.extend(versions(tally));
    section(&mut out, "Wasted requests");
    out.push(format!(
        "every call failed: {} of {} requests that had calls",
        tally.all_failed, tally.with_calls
    ));
    out.push(format!(
        "calls repeated after they failed: {}",
        tally.repeated
    ));
    out.push(format!(
        "reads repeated with nothing in between: {}",
        tally.reread
    ));
    failures(&mut out, tally);
    questions(&mut out, tally);
    agents(&mut out, tally);
    sizes(&mut out, tally);
    ends(&mut out, tally);
    let left = [
        (
            tally.not_counted.unmatched_calls,
            "calls that no line says the end of",
        ),
        (tally.not_counted.strays, "released lines with no call line"),
        (
            tally.not_counted.skipped_unknown,
            "unknown journal lines skipped",
        ),
    ];
    if left.iter().any(|(count, _)| *count > 0) {
        section(&mut out, "Not counted");
        let said = left.iter().filter(|(count, _)| *count > 0);
        out.extend(said.map(|(count, what)| format!("{what}: {count}")));
    }
    // A line of its own for each, not one paragraph.
    let mut joined = String::new();
    for line in out {
        joined.push_str(&line);
        joined.push('\n');
    }
    joined
}

/// The rows at `width` cells.
pub fn of(tally: &Tally, width: usize, measure: fn(char) -> usize) -> Vec<String> {
    let room = Room {
        width,
        measure,
        draw: Draw::Full,
    };
    let from = Resume::default();
    (markdown::rows(&text(tally), from, true, true, room).into_iter())
        .map(|row| row.line.text)
        .collect()
}
