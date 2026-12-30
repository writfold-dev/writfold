//! `[a.b]` table headers of a [`super::toml::Dialect::Tables`] file: the
//! name is one or more bare or quoted segments; an array of tables is
//! refused, except as `[[name]]` rows in a [`super::toml::Dialect::Rows`] file; a table given twice, or named like a top-level value, is
//! reported at its header, and its entries are read and dropped so a
//! second fault in it is still found.
use super::Sink;
use super::lex::{Cursor, Fault};
use super::toml::{Doc, Spanned, Table, Target, quoted_key};
use crate::diag::Span;

fn bare(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

fn expected(cur: &Cursor<'_>, why: &str, label: &'static str) -> Fault {
    let at = cur.pos;
    let size = cur.peek().filter(|c| !matches!(c, '\n' | '\r'));
    let span = Span::new(at, at.saturating_add(size.map_or(0, char::len_utf8)));
    Fault::new("syntax.expected", span, why.into(), label)
}

/// One segment of a header: a bare word or a quoted key.
fn segment(cur: &mut Cursor<'_>, first: bool) -> Result<Spanned<String>, Fault> {
    if matches!(cur.peek(), Some('"' | '\'')) {
        return quoted_key(cur).map_err(|(f, _)| f);
    }
    let start = cur.pos;
    while matches!(cur.peek(), Some(c) if bare(c)) {
        cur.bump();
    }
    if cur.pos > start {
        let value = cur.slice(start, cur.pos).to_owned();
        return Ok(Spanned {
            value,
            span: Span::new(start, cur.pos),
        });
    }
    let (why, help) = match first {
        true => (
            "a table header needs a name",
            "write the name between the brackets: [name]",
        ),
        false => (
            "expected a name after `.` in a table header",
            "write a name after the `.`, or remove the `.`",
        ),
    };
    Err(expected(cur, why, "expected a name").help(help.into()))
}

/// `[` name (`.` name)* `]`, the cursor on the `[`.
fn path(cur: &mut Cursor<'_>, rows: bool) -> Result<(Vec<Spanned<String>>, bool), Fault> {
    let open = cur.pos;
    cur.bump();
    let row = rows && cur.peek() == Some('[');
    if row {
        cur.bump();
    }
    if !row && cur.peek() == Some('[') {
        let why = "arrays of tables are not used in these files";
        let fault = Fault::new(
            "syntax.subset",
            Span::new(open, open.saturating_add(2)),
            why.into(),
            "",
        );
        return Err(fault.help("write a table as [name]".into()));
    }
    let mut out: Vec<Spanned<String>> = Vec::new();
    loop {
        cur.blank();
        out.push(segment(cur, out.is_empty())?);
        cur.blank();
        match cur.peek() {
            Some('.') => {
                cur.bump();
            }
            Some(']') if row => {
                cur.bump();
                if cur.peek() != Some(']') {
                    let why = "a row header ends with `]]`";
                    return Err(expected(cur, why, "expected `]]`"));
                }
                cur.bump();
                return Ok((out, true));
            }
            Some(']') => {
                cur.bump();
                return Ok((out, false));
            }
            Some('\n' | '\r') | None => {
                let span = Span::new(open, cur.line_end());
                let why = "this table header is not closed";
                let fault = Fault::new("syntax.expected", span, why.into(), "expected `]`");
                return Err(fault.help("add `]` at the end of the header".into()));
            }
            Some(_) => {
                let why = "expected `.` or `]` in a table header";
                let fault = expected(cur, why, "expected `.` or `]`");
                return Err(fault.help("separate the names with `.`".into()));
            }
        }
    }
}

/// Read a header line; the table it opens, or why its entries are dropped.
pub fn header(cur: &mut Cursor<'_>, doc: &mut Doc, sink: &mut Sink<'_>, rows: bool) -> Target {
    let start = cur.pos;
    let (path, row) = match path(cur, rows) {
        Ok(found) => found,
        Err(fault) => {
            sink.fault(fault);
            cur.skip_line();
            return Target::Discard;
        }
    };
    let header = Span::new(start, cur.pos);
    cur.blank();
    if !matches!(cur.peek(), None | Some('\n' | '\r')) {
        let why = "expected the end of the line after a table header";
        sink.fault(expected(cur, why, "unexpected after the header"));
        cur.skip_line();
        return Target::Discard;
    }
    cur.skip_line();
    let table = Table {
        path,
        header,
        entries: Vec::new(),
        row,
    };
    admit(doc, table, sink)
}

/// Add `table` unless it is given twice or is named like a value.
fn admit(doc: &mut Doc, table: Table, sink: &mut Sink<'_>) -> Target {
    let name = table.name();
    let first = table.path.first().map_or("", |p| p.value.as_str());
    if let Some(value) = doc.get(first) {
        let line = sink.at(value.key.span).line;
        let why = format!(
            "`{first}` is given as a value on line {line}, and `[{name}]` makes it a table"
        );
        let d = sink.error("key.type", Some(table.header), why);
        d.label("a table where a value was expected");
        d.help(format!("remove the `{first}` line, or rename this table"));
        return Target::Discard;
    }
    let same = |t: &&Table| {
        let names = |t: &Table| t.path.iter().map(|p| p.value.clone()).collect::<Vec<_>>();
        names(t) == names(&table)
    };
    if table.row {
        if let Some(earlier) = doc.tables.iter().find(|t| !t.row && same(t)) {
            let line = sink.at(earlier.header).line;
            let why = format!(
                "`[{name}]` was already given as a table on line {line}, so `[[{name}]]` cannot reuse it"
            );
            let d = sink.error("key.twice", Some(table.header), why);
            d.label("row header collides with table");
            d.help(format!("write every `{name}` block as `[[{name}]]`"));
            d.note(format!("first given on line {line}"));
            return Target::Discard;
        }
        doc.tables.push(table);
        return Target::Table(doc.tables.len().saturating_sub(1));
    }
    if let Some(earlier) = doc.tables.iter().find(same) {
        let line = sink.at(earlier.header).line;
        let why = if earlier.row {
            format!(
                "`[[{name}]]` was already given as an array of tables on line {line}, so `[{name}]` cannot reuse it"
            )
        } else {
            format!("table `[{name}]` is given twice")
        };
        let d = sink.error("key.twice", Some(table.header), why);
        d.label("given again");
        d.help(if earlier.row {
            format!("write every `{name}` block as `[[{name}]]`")
        } else {
            "merge the two tables into one, or rename one".into()
        });
        d.note(format!("first given on line {line}"));
        return Target::Discard;
    }
    doc.tables.push(table);
    Target::Table(doc.tables.len().saturating_sub(1))
}
