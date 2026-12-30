//! The output contract shared by every verb: budgeted rows, notes, and a
//! trailer that is always the last line. Each row group costs
//! `ceil((bytes + 1) / 4)` estimated tokens per line, rows stop at a group
//! boundary, and the resume cursor ([`crate::cursor`], v2) is bound to the
//! query digest, the KB pin digest and the digest of all rows.
mod delivery;
mod session;
pub use session::Answers;

use crate::cursor::{Binding, Cursor};
use crate::error::Result;
use crate::hex::hex;
use crate::index::{IndexState, Pin};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

/// One argument for a POSIX shell, including record IDs containing punctuation.
pub(crate) fn shell_word(value: &str) -> String {
    let plain = !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_./:@,=+".contains(&b));
    if plain {
        value.to_owned()
    } else {
        format!("'{}'", value.replace('\'', r"'\''"))
    }
}

/// Shell quoting preserves one argument, but does not stop an option-like
/// ID from being parsed as a flag. Bind it to `--run` in the same argument.
pub(crate) fn run_arg(id: &str) -> String {
    let separator = if id.starts_with('-') { "=" } else { " " };
    format!("--run{separator}{}", shell_word(id))
}

/// `resume` takes a positional ID. Put options before `--` when needed,
/// and never offer attachment for an ID the pointer cannot encode.
pub(crate) fn attach_command(id: &str) -> Option<String> {
    crate::workspace::seat::pointer_line(id).ok()?;
    let word = shell_word(id);
    Some(if id.starts_with('-') {
        format!("writfold kb resume --here -- {word}")
    } else {
        format!("writfold kb resume {word} --here")
    })
}

/// A continuation line (`why:`, `cite:`, `via:` …) of the row above it.
#[derive(Clone, Debug, Default)]
pub struct More {
    pub label: &'static str,
    pub text: String,
    pub path: Option<String>,
    pub line: Option<u32>,
    pub flags: Vec<String>,
    pub status: Option<String>,
    /// JSON only: additive keys (`allowed`, `accepted` on a checklist item).
    pub extra: Vec<(&'static str, serde_json::Value)>,
}

/// The edge that reached an `impact` row, for JSON readers only; the text
/// form keeps `depth=N SRC REL DST (ORIGIN)`.
#[derive(Clone, Debug, Default)]
pub struct Walked {
    pub from: String,
    pub rel: String,
    pub to: String,
    pub origin: String,
    pub depth: usize,
}

/// One fact: `<kind> <id> [<status>] <text> @<path>[:<line>] [!<flag>…]`.
#[derive(Clone, Debug, Default)]
pub struct Row {
    pub kind: &'static str,
    pub id: String,
    pub status: Option<String>,
    pub text: String,
    pub path: Option<String>,
    pub line: Option<u32>,
    pub flags: Vec<String>,
    pub more: Vec<More>,
    /// Internal only. Selected dispute notices in this indivisible row.
    pub disputes: Vec<writfold_core::conflict::Finding>,
    /// Internal only. Carry the gate's policy judgment to the packet
    /// gatherer rather than inferring acceptance from display strings.
    pub gate_met: bool,
    /// The output section, for per-section omission counts.
    pub section: Option<&'static str>,
    /// JSON only: the walked edge (`edge`) and the record's title (`title`)
    /// of an `impact` row; absent keys on every other row.
    pub edge: Option<Walked>,
    pub title: Option<String>,
    /// JSON only: the tier that found a `find` or `match` row
    /// (`matched_on`); absent on every other verb's rows.
    pub matched_on: Option<&'static str>,
    /// JSON only: additive keys of a policy row (`accept`, `accepted`,
    /// `locked`, `summary` …); absent unless set.
    pub extra: Vec<(&'static str, serde_json::Value)>,
}

/// What a verb found, before paging.
#[derive(Clone, Debug, Default)]
pub struct Answer {
    /// Readable, total and unreadable files captured with the rows when
    /// the verb reads the shared index in a transaction.
    pub pinned_scope: Option<(usize, usize, usize)>,
    pub rows: Vec<Row>,
    pub notes: Vec<String>,
    /// `answer=unknown reason=<…>`.
    pub unknown: Option<&'static str>,
    /// A refusal (exit 3), such as an ambiguous target.
    pub refused: bool,
    /// The examined scope was incomplete for a verb-specific reason.
    pub partial: bool,
    /// The verb found a fault it reports in its rows (exit 1), such as an
    /// index that differs from a rebuild.
    pub failed: bool,
    /// Extra trailer counts such as `stale=` and `unverifiable=`.
    pub counts: Vec<(&'static str, usize)>,
    /// Trailer words such as `policy=moved` and `summary=complete`; in
    /// JSON, keys of the trailer.
    pub words: Vec<(&'static str, String)>,
    /// JSON only: further trailer keys (`passed`, `attested`, `waived`).
    pub trailer_json: Vec<(&'static str, serde_json::Value)>,
    /// The answer is not clean for a verb-specific reason (exit 2), such as
    /// a run whose policy moved since its pin.
    pub flagged: bool,
    /// A guardrail's verdict (`find --where --expect`, #317): `Some(true)`
    /// holds (exit 0 even when the scope is partial, since a witness holds in
    /// any universe), `Some(false)` is violated or unknown (exit 2).
    pub expected: Option<bool>,
    /// This command wrote: what the index could not say of it afterwards is
    /// told and is no exit 2 (#1720). Set where the answer is emitted.
    pub made: bool,
    /// The diagnostics of the files a person wrote that this verb read:
    /// `diagnostics` in JSON (present, maybe empty, when `Some`), and
    /// drawn on stderr by the application.
    pub report: Option<writfold_sources::diag::Report>,
    /// Text the application draws on stderr beside the rows, as it is
    /// (a delivery's findings drawn against the candidate). Not in JSON.
    pub drawn: Option<String>,
    /// JSON only: a derived document the verb adds to the envelope, under
    /// the key and as the value given (`kb vocab`'s normal form).
    pub document: Option<(&'static str, serde_json::Value)>,
}

/// The invocation: verb and arguments (they make the query digest), budget,
/// cursor and rendering.
#[derive(Clone, Debug)]
pub struct Frame {
    pub verb: String,
    pub args: Vec<String>,
    pub budget: usize,
    pub cursor: Option<String>,
    pub json: bool,
}

/// Build a [`Frame`] from a [`crate::place::Place`] for one verb call.
pub(crate) fn frame(request: &crate::place::Place, verb: &str, args: Vec<String>) -> Frame {
    Frame {
        verb: verb.to_owned(),
        args,
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    }
}

/// The snapshot the answer was read at.
pub struct Scope<'a> {
    pub pin: &'a Pin,
    pub index: IndexState,
    pub examined: usize,
    pub total: usize,
    pub unreadable: usize,
}

/// Rendered output and its exit code (0 complete, 2 partial/unknown/stale,
/// 3 refused).
pub struct Output {
    pub text: String,
    pub exit: u8,
    /// Diagnostics for stderr ([`Answer::report`]).
    pub report: Option<writfold_sources::diag::Report>,
    /// Diagnostics that are the answer (`kb lint`): drawn on stdout,
    /// before the text.
    pub shown: Option<writfold_sources::diag::Report>,
    /// Drawn on stderr as it is ([`Answer::drawn`]).
    pub drawn: Option<String>,
}

fn plain(text: &str, space_ok: bool) -> bool {
    !text.is_empty()
        && !text.starts_with('"')
        && !text
            .chars()
            .any(|c| c.is_control() || (!space_ok && c.is_whitespace()))
}

/// Raw unless a control character, a leading quote (or, for IDs and paths,
/// whitespace) forces a JSON string literal.
fn shown(text: &str, space_ok: bool) -> String {
    if plain(text, space_ok) {
        text.to_owned()
    } else {
        Value::String(text.to_owned()).to_string()
    }
}

fn position(out: &mut String, path: Option<&String>, line: Option<u32>, flags: &[String]) {
    if let Some(path) = path {
        out.push_str(" @");
        out.push_str(&shown(path, false));
        if let Some(line) = line {
            out.push_str(&format!(":{line}"));
        }
    }
    for flag in flags {
        out.push_str(" !");
        out.push_str(flag);
    }
}

/// The compact text of one row group (no final line break).
pub fn render_row(row: &Row) -> String {
    let mut out = format!("{} {}", row.kind, shown(&row.id, false));
    if let Some(status) = &row.status {
        out.push_str(&format!(" [{}]", shown(status, false)));
    }
    if !row.text.is_empty() {
        out.push(' ');
        out.push_str(&shown(&row.text, true));
    }
    position(&mut out, row.path.as_ref(), row.line, &row.flags);
    for more in &row.more {
        out.push_str(&format!("\n  {}: {}", more.label, shown(&more.text, true)));
        position(&mut out, more.path.as_ref(), more.line, &more.flags);
    }
    out
}

/// The estimated tokens one row takes in a page, as the pager counts it.
pub fn row_cost(row: &Row) -> usize {
    cost(&render_row(row))
}

fn cost(text: &str) -> usize {
    text.split('\n')
        .map(|line| (line.len() + 1).div_ceil(4))
        .sum()
}

/// The first 12 hex digits identify the query in the trailer; the full
/// digest binds the cursor.
pub fn query_digest(frame: &Frame) -> String {
    let mut material = format!("writfold-kb-query/1\n{}\n", frame.verb);
    for arg in &frame.args {
        material.push_str(arg);
        material.push('\n');
    }
    material.push_str(&format!("budget={}", frame.budget));
    hex(&Sha256::digest(material.as_bytes()))
}

struct Page {
    from: usize,
    to: usize,
    needs: Option<usize>,
    cursor: Option<String>,
}

fn page(groups: &[String], frame: &Frame, query: &str, pin: &Pin) -> Result<Page> {
    let mut view = Sha256::new();
    for group in groups {
        view.update(group.as_bytes());
        view.update(b"\n");
    }
    let view = hex(&view.finalize());
    let binding = Binding {
        program: query,
        commit: &pin.digest,
        view: &view,
    };
    let from = match &frame.cursor {
        Some(text) => Cursor::parse(text)?.resume(&binding, groups.len())?,
        None => 0,
    };
    let (mut to, mut used) = (from, 0);
    while to < groups.len() && used + cost(&groups[to]) <= frame.budget {
        used += cost(&groups[to]);
        to += 1;
    }
    let needs = (to == from && to < groups.len()).then(|| cost(&groups[to]));
    // No cursor when no row fits: resuming would make no progress; `needs`
    // says what budget the next row takes.
    let cursor = (to < groups.len() && to > from).then(|| Cursor::issue(&binding, to).to_string());
    Ok(Page {
        from,
        to,
        needs,
        cursor,
    })
}

/// The exit status of an answer: 1 failed, 3 refused, a guardrail's own
/// verdict when it has one, else 2 for anything partial or flagged.
fn exit_code(answer: &Answer, uneasy: bool) -> u8 {
    if answer.failed {
        1
    } else if answer.refused {
        3
    } else if let Some(holds) = answer.expected {
        if holds { 0 } else { 2 }
    } else if uneasy || answer.flagged {
        2
    } else {
        0
    }
}

/// Page, render and classify one answer.
pub fn emit(answer: &Answer, frame: &Frame, scope: &Scope<'_>) -> Result<Output> {
    let query = query_digest(frame);
    let groups: Vec<String> = answer.rows.iter().map(render_row).collect();
    let page = page(&groups, frame, &query, scope.pin)?;
    let mut omitted_by: Vec<(&str, usize)> = Vec::new();
    for row in &answer.rows[page.to..] {
        let name = row.section.unwrap_or("rows");
        match omitted_by.iter_mut().find(|(n, _)| *n == name) {
            Some((_, count)) => *count += 1,
            None => omitted_by.push((name, 1)),
        }
    }
    let delivered = delivery::account(answer, &page).cut(answer, &page, frame.budget);
    let partial = answer.partial
        || delivered.partial
        || answer.unknown.is_some()
        || scope.unreadable > 0
        || matches!(scope.index, IndexState::Behind(_));
    let uneasy = partial && !answer.made;
    let flagged = answer.counts.iter().any(|(name, n)| {
        *n > 0
            && matches!(
                *name,
                "stale"
                    | "unverifiable"
                    | "open"
                    | "failed"
                    | "unknown"
                    | "invalid"
                    | "disagree"
                    | "disorder"
                    | "missing"
                    | "ambiguous"
                    | "miss"
                    | "not-accepted"
            )
    });
    let exit = exit_code(answer, uneasy || flagged);
    let trailer = Trailer {
        answer,
        counts: &delivered.counts,
        scope,
        page: &page,
        omitted_by: &omitted_by,
        partial,
        query: &query,
        total: groups.len(),
    };
    let text = if frame.json {
        let rows = &answer.rows[page.from..page.to];
        crate::emit_json::body(answer, frame, trailer.json(), rows, &delivered.notes)
    } else {
        let mut text = String::new();
        for group in &groups[page.from..page.to] {
            text.push_str(group);
            text.push('\n');
        }
        for note in delivered.notes.iter() {
            text.push_str(&format!("# note: {note}\n"));
        }
        text.push_str(&trailer.line());
        text.push('\n');
        text
    };
    let report = match frame.json {
        true => None,
        false => answer.report.clone(),
    };
    Ok(Output {
        text,
        exit,
        report,
        shown: None,
        drawn: answer.drawn.clone().filter(|_| !frame.json),
    })
}

struct Trailer<'a> {
    answer: &'a Answer,
    counts: &'a [(&'static str, usize)],
    scope: &'a Scope<'a>,
    page: &'a Page,
    omitted_by: &'a [(&'a str, usize)],
    partial: bool,
    query: &'a str,
    total: usize,
}

impl Trailer<'_> {
    fn line(&self) -> String {
        let (s, p) = (self.scope, self.page);
        let mut out = format!(
            "# coverage={} records={}/{} shown={} omitted={}",
            if self.partial { "partial" } else { "complete" },
            s.examined,
            s.total,
            p.to - p.from,
            self.total - p.to
        );
        if self.omitted_by.len() > 1 || self.omitted_by.first().is_some_and(|(n, _)| *n != "rows") {
            let parts: Vec<String> = self
                .omitted_by
                .iter()
                .map(|(n, c)| format!("{n}:{c}"))
                .collect();
            out.push_str(&format!(" omitted_by={}", parts.join(",")));
        }
        if let Some(reason) = self.answer.unknown {
            out.push_str(&format!(" answer=unknown reason={reason}"));
        }
        for (name, count) in self.counts {
            out.push_str(&format!(" {name}={count}"));
        }
        for (name, word) in &self.answer.words {
            out.push_str(&format!(" {name}={word}"));
        }
        if s.unreadable > 0 {
            out.push_str(&format!(" unreadable={}", s.unreadable));
        }
        if let Some(needs) = p.needs {
            out.push_str(&format!(" needs={needs}"));
        }
        out.push_str(&format!(
            " kb={} index={} cursor={} q={}",
            s.pin.label(),
            s.index.label(),
            p.cursor.as_deref().unwrap_or("none"),
            &self.query[..12]
        ));
        out
    }

    fn json(&self) -> Value {
        let (s, p) = (self.scope, self.page);
        let counts: Map<String, Value> = self
            .counts
            .iter()
            .map(|(n, c)| ((*n).to_owned(), json!(c)))
            .collect();
        let omitted_by: Map<String, Value> = self
            .omitted_by
            .iter()
            .map(|(n, c)| ((*n).to_owned(), json!(c)))
            .collect();
        let mut out = json!({"coverage": if self.partial { "partial" } else { "complete" },
               "records_examined": s.examined, "records_total": s.total,
               "shown": p.to - p.from, "omitted": self.total - p.to, "omitted_by": omitted_by,
               "answer": if self.answer.unknown.is_some() { "unknown" } else { "known" },
               "reason": self.answer.unknown, "counts": counts, "unreadable": s.unreadable,
               "needs": p.needs, "kb": s.pin.label(), "index": s.index.label(),
               "cursor": p.cursor, "q": &self.query[..12]});
        for (name, word) in &self.answer.words {
            out[*name] = json!(word);
        }
        for (name, value) in &self.answer.trailer_json {
            out[*name] = value.clone();
        }
        out
    }
}
