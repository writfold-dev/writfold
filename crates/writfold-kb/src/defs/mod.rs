//! The files a person or an agent writes by hand (gate definitions, guard
//! rules, plan templates …): one reader with spans ([`toml`]), typed
//! access that reports every fault ([`fields`]), and the sink the faults
//! go to. Every fault becomes a [`Diagnostic`] with the file, line and
//! column, ready for [`writfold_core::diag::render`].
use writfold_core::diag::{Diagnostic, Report, Severity};

pub mod called_by;
pub mod discover;
pub mod graph;
mod graph_edges;
mod graph_flow;
pub mod graph_kb;
mod graph_plan;
pub mod graph_reach;
mod graph_route;
pub mod jsonl;
pub mod lint;
pub mod lint_agents_from;
pub mod lint_aliases;
pub mod lint_covers;
pub mod lint_cycles;
pub mod lint_flow;
mod lint_guardrails;
pub mod lint_items_from;
pub mod lint_links;
pub mod lint_looks;
pub mod lint_out;
pub mod lint_policy;
pub mod lint_refs;
pub mod lint_runs;
pub mod lint_site;
pub mod lint_unreferenced;
pub mod lint_vocab;
pub mod md_refs;
pub(crate) mod queries;
pub mod records;
mod records_vocab;
pub mod text_lint;
pub mod text_refs;

pub use writfold_sources::defs::{Sink, array, closed, doc, fields, lex, table, toml, why};

pub use fields::{Check, Field};
pub use toml::{Dialect, Doc, Entry, Slot, Spanned, Table, Text, Value};

/// `schema`, which every kind of file states exactly.
pub fn schema(c: &mut Check<'_>, want: &str) {
    let Some(schema) = c.need_text("schema", &format!("schema = \"{want}\"")) else {
        return;
    };
    if schema.str() != want {
        let why = format!("`schema` must be \"{want}\"");
        let d = c.error("value.unknown", Some(schema.span), why);
        d.label("not this file's schema");
        d.help(format!("write schema = \"{want}\""));
    }
}

/// An optional one-line `description`.
pub fn description(c: &mut Check<'_>) -> Option<Option<String>> {
    match c.text("description") {
        Field::Absent => Some(None),
        Field::Bad => None,
        Field::Got(d) if d.str().contains(['\n', '\r']) => {
            let why = "`description` must be one line".into();
            c.error("value.form", Some(d.span), why)
                .label("holds a line break");
            None
        }
        Field::Got(d) => Some(Some(d.value.text)),
    }
}

/// A file that could not be used: where it is and why.
#[derive(Clone, Debug)]
pub struct Problem {
    /// As rows show it, relative to its root.
    pub path: String,
    pub report: Report,
}

impl Problem {
    /// A problem about the file as a whole (unreadable, defined twice).
    pub fn whole(path: &str, shown: &str, code: &'static str, why: String) -> Self {
        let d = Diagnostic::new(Severity::Error, code, shown, why);
        Problem {
            path: path.to_owned(),
            report: Report {
                sources: Vec::new(),
                diagnostics: vec![d],
            },
        }
    }

    /// The compact line of the first diagnostic, `(+N more)` after it.
    pub fn why(&self) -> String {
        why(&self.report)
    }
}

/// Read a file's text, reporting what makes it unusable.
#[expect(
    clippy::map_err_ignore,
    reason = "Utf8Error only carries a byte offset; the refusal names the field that was not UTF-8"
)]
pub fn read_text(path: &std::path::Path, shown: &str) -> Result<String, Problem> {
    let bytes = writfold_runtime::fs::read_file(path).map_err(|e| {
        Problem::whole(
            shown,
            shown,
            "file.unreadable",
            format!("cannot be read: {e}"),
        )
    })?;
    String::from_utf8(bytes)
        .map_err(|_| Problem::whole(shown, shown, "file.unreadable", "is not UTF-8 text".into()))
}

pub use crate::emit_json::json;

/// The row of a definition file that does not parse: its text is the
/// first fault, its source that fault's line; `help:` and `next:
/// writfold kb lint <path>` follow.
pub fn invalid_row(
    kind: &'static str,
    id: &str,
    problem: &Problem,
    section: Option<&'static str>,
) -> crate::emit::Row {
    let first = problem.report.diagnostics.first();
    let shown = first.map_or_else(|| problem.path.clone(), |d| d.file.clone());
    let mut more = Vec::new();
    if let Some(help) = first.and_then(|d| d.help.clone()) {
        more.push(crate::emit::More {
            label: "help",
            text: help,
            ..Default::default()
        });
    }
    more.push(crate::emit::More {
        label: "next",
        text: format!("writfold kb lint {shown}"),
        ..Default::default()
    });
    crate::emit::Row {
        kind,
        id: id.to_owned(),
        status: Some("invalid".into()),
        text: first.map_or_else(String::new, |d| d.message.clone()),
        path: Some(shown),
        line: Some(first.and_then(|d| d.at).map_or(1, |a| a.line)),
        flags: vec!["invalid".into()],
        more,
        section,
        ..Default::default()
    }
}

/// The stem of a definition's file name: what a row names it by.
pub fn stem(path: &str) -> &str {
    path.rsplit('/')
        .next()
        .unwrap_or("")
        .trim_end_matches(".toml")
}
