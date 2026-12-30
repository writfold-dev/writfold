//! A query file of `find --eval` as text: what a line says and what is
//! wrong with it (#1391: moved below `kb lint`).
use crate::defs::{Field, Sink, jsonl};
use crate::error::{KbError, Result};
use serde_json::Value;

/// Where the queries are, relative to the KB root.
pub const DEFAULT: &str = ".writfold/queries.jsonl";
const KEYS: [&str; 3] = ["query", "expect", "note"];

/// One query line.
pub(crate) struct Query {
    pub(crate) line: u32,
    pub(crate) text: String,
    pub(crate) wanted: Vec<String>,
    /// The class a `note` names before its first `:`, without a leading
    /// code such as `N01` (`"N01 naming gap: …"` is `naming gap`).
    pub(crate) class: Option<String>,
}

/// The class of a note, if it names one.
fn class(note: &str) -> Option<String> {
    let (head, _) = note.split_once(':')?;
    let head = head.trim();
    let coded = |w: &str| {
        let digits = w.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        digits.len() < w.len() && !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())
    };
    let head = match head.split_once(' ') {
        Some((code, rest)) if coded(code) => rest.trim(),
        _ => head,
    };
    (!head.is_empty()).then(|| head.to_owned())
}

/// One query line, or nothing (its faults reported).
fn query(sink: &mut Sink<'_>, l: &jsonl::Line<'_>) -> Option<Query> {
    let mut ok = jsonl::unknown(sink, l, &KEYS, "not a query key");
    let text = match jsonl::text(sink, l, "query") {
        Field::Got(q) if !q.trim().is_empty() => Some(q),
        Field::Got(_) => {
            let why = "`query` must not be empty".into();
            sink.error("key.range", l.value("query"), why)
                .label("empty");
            None
        }
        Field::Absent => {
            jsonl::missing(
                sink,
                l,
                "query",
                "a query line",
                "\"query\": \"the words to find\"",
            );
            None
        }
        Field::Bad => None,
    };
    let wanted: Option<Vec<String>> = match l.map.get("expect") {
        None => {
            jsonl::missing(
                sink,
                l,
                "expect",
                "a query line",
                "\"expect\": [\"<record ID>\"]",
            );
            None
        }
        Some(Value::Array(items)) if items.is_empty() => {
            let why = "`expect` needs at least one record ID".into();
            sink.error("key.range", l.value("expect"), why)
                .label("empty");
            None
        }
        Some(Value::Array(items)) if items.iter().all(Value::is_string) => Some(
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
        ),
        Some(_) => {
            let why = "`expect` must be an array of record IDs".into();
            sink.error("key.type", l.value("expect"), why)
                .label("expected an array of strings");
            None
        }
    };
    ok &= jsonl::text(sink, l, "note") != Field::Bad;
    let line = u32::try_from(l.number).unwrap_or(u32::MAX);
    let (text, wanted) = (text?, wanted?);
    let class = l.map.get("note").and_then(Value::as_str).and_then(class);
    ok.then_some(Query {
        line,
        text,
        wanted,
        class,
    })
}

/// Every query of the file, or every fault of it.
pub(crate) fn parse(text: &str, shown: &str) -> Result<Vec<Query>> {
    let mut sink = Sink::new(shown, text);
    let lines = jsonl::objects(&mut sink, text, "a query line");
    let queries: Vec<Query> = lines.iter().filter_map(|l| query(&mut sink, l)).collect();
    match sink.found.is_empty() {
        true => Ok(queries),
        false => Err(KbError::Definition(Box::new(sink.report()))),
    }
}

/// The faults of a query file's text, for `kb lint` (its `expect` IDs
/// need the index and are judged by `find --eval`).
pub fn lint(text: &str, shown: &str) -> Option<writfold_sources::diag::Report> {
    match parse(text, shown) {
        Err(KbError::Definition(report)) => Some(*report),
        _ => None,
    }
}
