//! The one TOML reader for `harness.toml` (#1677, #1354), built on
//! `writfold_sources::defs` (`Check`, `Field`, `Dialect::Rows`).
//! Every fault reports its line and column; old keys (`[effects]`,
//! `[web] allow`, `[outside] never`, `[model] children`, `[[kept]]`,
//! `[run] pass`) are refused with a single line naming the new statement
//! spelling.
mod screen;
mod tables;

use super::{Declared, SCHEMA};
use writfold_harness::standings::{ScopeKind, StatementTable};
use writfold_sources::defs::{Check, Dialect, Field, Slot, Spanned, Value};

/// One `[hold]` / `[ask]` / `[never]` / `[only]` (or `[[...]]`) block as read
/// from a harness file, with line numbers for diagnostics and `/mode`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StatementBlock {
    pub table: StatementTable,
    pub line: usize,
    /// Optional `in = "..."` tree path, and its line.
    pub in_tree: Option<(String, usize)>,
    /// Parsed scopes `(kind, target, raw_scope, line)`.
    pub scopes: Vec<ParsedScope>,
}

/// One validated scope string inside a statement table.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ParsedScope {
    pub kind: ScopeKind,
    pub target: Option<String>,
    pub raw: String,
    pub line: usize,
}

/// Parse `text` as a `writfold-harness/1` file through `writfold_sources::defs`.
pub fn parse(text: &str) -> Result<Declared, String> {
    parse_named(super::kept::HARNESS_FILE, text)
}

/// Parse `text` naming `file` in diagnostics.
pub fn parse_named(file: &str, text: &str) -> Result<Declared, String> {
    let mut check = Check::read_in(file, text, "a harness file", Dialect::Rows);
    let mut declared = Declared::default();
    check_top(&mut check);
    let count = check.doc.tables.len();
    for at in 0..count {
        let Some(table) = check.doc.tables.get(at) else {
            continue;
        };
        let path: Vec<String> = table.path.iter().map(|s| s.value.clone()).collect();
        let row = table.row;
        let header = table.header;
        let line = usize::try_from(check.sink.at(header).line).unwrap_or(1);
        read_table(&mut check, &mut declared, at, (&path, row, header, line));
    }
    check
        .finish(Some(declared))
        .map_err(|report| format_error(&report))
}

/// Format the first diagnostic cleanly, preserving `line N:col M` (and
/// `line N:` so existing callers looking for line numbers find it).
fn format_error(report: &writfold_sources::diag::Report) -> String {
    let Some(first) = report.diagnostics.first() else {
        return "invalid harness file".to_owned();
    };
    match &first.at {
        Some(at) => format!("line {}:{}: {}", at.line, at.col, first.message),
        None => first.message.clone(),
    }
}

fn check_top(check: &mut Check<'_>) {
    let keys: Vec<(String, writfold_sources::diag::Span)> = check
        .doc
        .entries
        .iter()
        .map(|e| (e.key.value.clone(), e.key.span))
        .collect();
    for (k, span) in keys {
        if k != "schema" {
            check.error("key.unknown", Some(span), format!("`{k}` is not read here"));
        }
    }
    match check.text("schema") {
        Field::Got(v) if v.str() == SCHEMA => {}
        Field::Got(v) => {
            let why = format!("`schema` must be \"{SCHEMA}\", not \"{}\"", v.str());
            check.error("key.value", Some(v.span), why);
        }
        Field::Absent => {
            if !check.sink.recovered {
                check.error(
                    "key.missing",
                    None,
                    format!("the file says no schema = \"{SCHEMA}\""),
                );
            }
        }
        Field::Bad => {}
    }
}

fn read_table(
    check: &mut Check<'_>,
    declared: &mut Declared,
    at: usize,
    (path, row, header, line): (&[String], bool, writfold_sources::diag::Span, usize),
) {
    let names: Vec<&str> = path.iter().map(String::as_str).collect();
    match (names.as_slice(), row) {
        (["hold"], _) => read_statement(check, declared, at, StatementTable::Hold, line),
        (["ask"], _) => read_statement(check, declared, at, StatementTable::Ask, line),
        (["never"], _) => read_statement(check, declared, at, StatementTable::Never, line),
        (["only"], _) => read_statement(check, declared, at, StatementTable::Only, line),
        (["effects"], _) => {
            check.error(
                "key.removed",
                Some(header),
                "`[effects]` was replaced by `[hold]`, `[ask]` and `[never]` with `scopes = [...]`"
                    .into(),
            );
        }
        (["web"], _) => {
            check.error(
                "key.removed",
                Some(header),
                "`[web] allow` was replaced by `[hold]` (operator) or `[only]` (project) with `scopes = [\"web:...\"]`"
                    .into(),
            );
        }
        (["outside"], _) => {
            check.error(
                "key.removed",
                Some(header),
                "`[outside] never` was replaced by `[never]` with `scopes = [\"outside:...\"]`"
                    .into(),
            );
        }
        (["kept"], _) => {
            check.error(
                "key.removed",
                Some(header),
                "`[[kept]]` was replaced by `[[hold]]` with `in = \"...\"` and `scopes = [\"read:...\", \"work:...\"]`"
                    .into(),
            );
        }
        (["mode", "under"], true) => tables::read_mode_under(check, declared, at, line),
        (["mcp", name], false) => tables::read_mcp(check, declared, at, name, line),
        (["run"], false) => tables::read_run(check, declared, at, line),
        (["mode"], false) => tables::read_mode(check, declared, at),
        (["model"], false) => tables::read_model(check, declared, at, line),
        (["screen"], false) => screen::read_screen(check, declared, at, line),
        (["compact"], false) => tables::read_compact(check, declared, at, line),
        (["usage"], false) => tables::read_usage(check, declared, at),
        (["instructions"], false) => tables::read_instructions(check, declared, at),
        (["reports"], false) => tables::read_reports(check, declared, at, line),
        (["turn"], false) => tables::read_turn(check, declared, at),
        (["goal"], false) => tables::read_goal(check, declared, at, line),
        (["tasks"], false) => tables::read_tasks(check, declared, at),
        (["start"], false) => tables::read_start(check, declared, at),
        (["update"], false) => tables::read_update(check, declared, at),
        _ => {
            let joined = names.join(".");
            let shown = if row {
                format!("`[[{joined}]]`")
            } else {
                format!("`[{joined}]`")
            };
            check.error(
                "table.unknown",
                Some(header),
                format!("{shown} is not a table of this file"),
            );
        }
    }
}

fn read_statement(
    check: &mut Check<'_>,
    declared: &mut Declared,
    at: usize,
    table: StatementTable,
    line: usize,
) {
    let allowed: &[&str] = if table == StatementTable::Ask {
        &["scopes", "in", "wait_s"]
    } else {
        &["scopes", "in"]
    };
    check.within(at, "a statement table", |c| {
        tables::reject_unknown(c, allowed, table.name());
        if table == StatementTable::Ask
            && let Field::Got(wait) = c.int("wait_s", (1, i64::MAX), 60)
        {
            let wline = usize::try_from(c.sink.at(wait.span).line).unwrap_or(line);
            let secs = u64::try_from(wait.value).unwrap_or(0);
            declared.ask_wait = Some((secs, wline));
        }
        let in_tree = match c.text("in") {
            Field::Got(t) => {
                let iline = usize::try_from(c.sink.at(t.span).line).unwrap_or(line);
                let val = t.str().to_owned();
                if val.is_empty() || !valid_path(&val) {
                    c.error(
                        "key.value",
                        Some(t.span),
                        format!("`{val}`: `in` is an absolute path (or `~/…`) with no `..`"),
                    );
                    None
                } else {
                    Some((val, iline))
                }
            }
            Field::Absent | Field::Bad => None,
        };
        let mut parsed = Vec::new();
        if let Field::Got(list) = c.list("scopes") {
            for item in list.value {
                let sline = usize::try_from(c.sink.at(item.span).line).unwrap_or(line);
                if let Some(scope) = parse_scope(c, table, &item, sline) {
                    parsed.push(scope);
                }
            }
        }
        declared.statements.push(StatementBlock {
            table,
            line,
            in_tree,
            scopes: parsed,
        });
    });
}

fn parse_scope(
    c: &mut Check<'_>,
    table: StatementTable,
    item: &Spanned<writfold_sources::defs::Text>,
    line: usize,
) -> Option<ParsedScope> {
    let raw = item.str();
    let (kind_str, target) = match raw.split_once(':') {
        Some((k, t)) => (k, Some(t)),
        None => (raw, None),
    };
    let Some(kind) = ScopeKind::parse(kind_str) else {
        c.error(
            "scope.kind",
            Some(item.span),
            format!("`{kind_str}` is not a scope kind (in `{raw}`)"),
        );
        return None;
    };
    if let Some(t) = target
        && t.trim().is_empty()
    {
        c.error(
            "scope.target",
            Some(item.span),
            format!("`{raw}`: missing target after `:`"),
        );
        return None;
    }
    if table == StatementTable::Only && target.is_none() {
        c.error(
            "scope.target",
            Some(item.span),
            format!("`[only]` needs a target: write `{kind_str}:...`"),
        );
        return None;
    }
    if table == StatementTable::Hold && kind == ScopeKind::Outside && target.is_none() {
        c.error(
            "scope.outside",
            Some(item.span),
            "`outside` is never held, in any file".into(),
        );
        return None;
    }
    if let Some(t) = target
        && !validate_target(c, kind, t, item.span)
    {
        return None;
    }
    Some(ParsedScope {
        kind,
        target: target.map(str::to_owned),
        raw: raw.to_owned(),
        line,
    })
}

fn validate_target(
    c: &mut Check<'_>,
    kind: ScopeKind,
    target: &str,
    span: writfold_sources::diag::Span,
) -> bool {
    match kind {
        ScopeKind::Web => {
            let bare = target.trim_end_matches('/');
            let tail = bare.split_once("://").map_or("", |(_, rest)| rest);
            let plain = !tail.contains(['/', '?', '#']);
            if writfold_harness::web::origin_of(bare).is_some() && plain {
                true
            } else {
                c.error(
                    "scope.web",
                    Some(span),
                    format!(
                        "`{target}` is not an origin: write https://host or https://host:port, nothing after it"
                    ),
                );
                false
            }
        }
        ScopeKind::Read | ScopeKind::Write | ScopeKind::Work => {
            if valid_path(target) {
                true
            } else {
                c.error(
                    "scope.path",
                    Some(span),
                    format!("`{target}`: a folder is absolute (or `~/…`) with no `..`"),
                );
                false
            }
        }
        ScopeKind::Model | ScopeKind::Send | ScopeKind::Host => {
            if !target.contains(char::is_whitespace) {
                true
            } else {
                c.error(
                    "scope.target",
                    Some(span),
                    format!("`{target}` must be one word without spaces"),
                );
                false
            }
        }
        _ => true,
    }
}

pub(super) fn valid_path(named: &str) -> bool {
    let ok_prefix = named.starts_with('/') || named.starts_with("~/") || named == "~";
    if !ok_prefix {
        return false;
    }
    let check = named.strip_prefix("~/").unwrap_or(named);
    !std::path::Path::new(check)
        .components()
        .any(|c| c == std::path::Component::ParentDir)
}

/// Extract a string value or boolean value for keys like `[screen] bell`.
pub(super) fn raw_value<'a>(
    check: &'a Check<'_>,
    key: &str,
) -> Option<(&'a Value, writfold_sources::diag::Span)> {
    match check.doc.get(key).map(|e| &e.value) {
        Some(Slot::Value(v)) => Some((&v.value, v.span)),
        _ => None,
    }
}
