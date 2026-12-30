//! The crawl config (`crawl.toml`), read with the strict TOML subset the KB's
//! own files use (`writfold_sources::defs`), so a fault has a file, a line and
//! a column. Lifetimes use the citation grammar (`<N>d`, `<N>h`, `none`) but
//! are this file's own: the crawler never reads a KB.
//!
//! ```toml
//! schema = "writfold-crawl/1"
//! source = "web"
//! default_ttl = "30d"
//! allow = ["https://example.org"]
//! max_bytes = 5242880   # a body over this is an error, never kept
//! timeout = 30          # seconds for one request
//!
//! [seed.spec]
//! url = "https://example.org/spec/v2"
//! ttl = "7d"
//! ```
use crate::url;
use writfold_sources::defs::{Check, Dialect, Field, Spanned, Text};
use writfold_sources::diag::{Report, line};
use writfold_sources::instant::ttl;

pub const SCHEMA: &str = "writfold-crawl/1";
const WHAT: &str = "a crawl config";
const KEYS: [&str; 6] = [
    "schema",
    "source",
    "default_ttl",
    "allow",
    "max_bytes",
    "timeout",
];
/// A body over this many bytes is not kept (the KB refuses a snapshot over 5 MiB).
pub const MAX_BYTES: u64 = 5 * 1024 * 1024;
/// One request, connect to last byte, takes at most this many seconds.
pub const TIMEOUT: u64 = 30;

pub struct Seed {
    /// The URL key.
    pub url: String,
    pub ttl: Option<String>,
}

pub struct Config {
    pub source: String,
    /// The origins that may be fetched, redirects included.
    pub allow: Vec<String>,
    pub max_bytes: u64,
    pub timeout: u64,
    pub default_ttl: Option<String>,
    pub seeds: Vec<Seed>,
}

/// A lifetime in the citation grammar, reported at its value when it is not.
fn lifetime(c: &mut Check<'_>, key: &str) -> Option<String> {
    match c.text(key) {
        Field::Got(t) if ttl(Some(&t.value.text)).is_some() => Some(t.value.text),
        Field::Got(t) => {
            let why = format!("`{key}` is <N>d, <N>h or none");
            c.error("value.form", Some(t.span), why)
                .label("not a lifetime");
            None
        }
        _ => None,
    }
}

/// A whole number in `range`, or `default` when absent (a bad one is reported).
fn number(c: &mut Check<'_>, key: &str, range: (i64, i64), default: u64) -> u64 {
    match c.int(key, range, i64::try_from(default).unwrap_or(range.1)) {
        Field::Got(v) => u64::try_from(v.value).unwrap_or(default),
        _ => default,
    }
}

/// The origins the crawl may fetch from.
fn origins(c: &mut Check<'_>) -> Option<Vec<String>> {
    let list = c.need_list("allow", WHAT, "allow = [\"https://example.org\"]")?;
    let mut out = Vec::new();
    for item in &list {
        match url::key(item.str()) {
            Ok(k) => out.push(url::origin(&k).to_owned()),
            Err(why) => {
                c.error("value.form", Some(item.span), why)
                    .label("not an origin");
            }
        }
    }
    (!list.is_empty()).then_some(out)
}

fn seed(c: &mut Check<'_>, allowed: &[String]) -> Option<Seed> {
    let raw = c.need_text("url", "url = \"https://example.org/page\"")?;
    let life = lifetime(c, "ttl");
    c.unknown_keys(&["url", "ttl"], &["url", "ttl"], "not a seed key");
    let key = match url::key(raw.str()) {
        Ok(k) => k,
        Err(why) => {
            c.error("value.form", Some(raw.span), why)
                .label("not a URL");
            return None;
        }
    };
    if !allowed.iter().any(|o| o == url::origin(&key)) {
        let why = format!("{key} is outside the allowlist");
        c.error("value.form", Some(raw.span), why)
            .label("not allowed");
        return None;
    }
    Some(Seed {
        url: key,
        ttl: life,
    })
}

fn seeds(c: &mut Check<'_>, allowed: &[String]) -> Vec<Seed> {
    let tables: Vec<(usize, String, bool)> = c
        .doc
        .tables
        .iter()
        .enumerate()
        .map(|(i, t)| {
            (
                i,
                t.name(),
                t.path.len() == 2 && t.path.first().is_some_and(|p| p.value == "seed"),
            )
        })
        .collect();
    let mut out = Vec::new();
    for (i, name, ok) in tables {
        if !ok {
            let span = c.doc.tables.get(i).map(|t| t.header);
            let why = format!("a table is [seed.NAME], not [{name}]");
            c.error("key.unknown", span, why).label("not a seed");
            continue;
        }
        out.extend(c.within(i, "a seed", |c| seed(c, allowed)).flatten());
    }
    out
}

/// The first fault, `(+N more)` after it. A syntax fault quotes the text it
/// could not read, which may be a credential, so it is shown by its code and
/// position only.
fn shown(report: &Report) -> String {
    let more = report.diagnostics.len().saturating_sub(1);
    let first = report.diagnostics.first().map_or_else(String::new, |d| {
        match d.code.starts_with("syntax.") {
            true => {
                let at =
                    d.at.map_or(String::new(), |a| format!(":{}:{}", a.line, a.col));
                format!("{}{at}: {} (the text is not shown)", d.file, d.code)
            }
            false => line(d),
        }
    });
    match more {
        0 => first,
        n => format!("{first} (+{n} more)"),
    }
}

/// Read and check a config; the error is its first fault with file, line
/// and column, and never a value the file held.
pub fn parse(input: &str) -> Result<Config, String> {
    parse_with_seeds(input, true)
}

/// Read and check a config, allowing empty `[seed.*]` when seeds come from
/// `--seeds FILE` (#1620).
pub fn parse_with_seeds(input: &str, require_seeds: bool) -> Result<Config, String> {
    let mut c = Check::read_in("crawl.toml", input, WHAT, Dialect::Tables);
    let schema = c.need_text("schema", &format!("schema = \"{SCHEMA}\""));
    if let Some(s) = schema.as_ref().filter(|s| s.str() != SCHEMA) {
        let span = Some(s.span);
        c.error("schema.version", span, format!("schema must be {SCHEMA:?}"))
            .label("not this version");
    }
    let source = match c.text("source") {
        Field::Got(Spanned {
            value: Text { text, .. },
            ..
        }) => Some(text),
        _ => None,
    };
    let default_ttl = lifetime(&mut c, "default_ttl");
    let allowed = origins(&mut c);
    let max_bytes = number(&mut c, "max_bytes", (1, 64 << 20), MAX_BYTES);
    let timeout = number(&mut c, "timeout", (1, 600), TIMEOUT);
    c.unknown_keys(&KEYS, &KEYS, "not a crawl key");
    let found = seeds(&mut c, allowed.as_deref().unwrap_or(&[]));
    if require_seeds && found.is_empty() && c.sink.errors() == 0 {
        c.error(
            "key.missing",
            None,
            "a crawl config needs a [seed.NAME] table".into(),
        );
    }
    let cfg = Config {
        source: source.unwrap_or_else(|| "web".to_owned()),
        allow: allowed.unwrap_or_default(),
        max_bytes,
        timeout,
        default_ttl,
        seeds: found,
    };
    c.finish(Some(cfg)).map_err(|r| shown(&r))
}

#[cfg(test)]
mod tests;
