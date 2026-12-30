//! The tables of the vocabulary schemas: which a schema takes
//! ([`tables`]), and the `[field.<key>]` tables of a kind ([`fields`]):
//! `type` (`string`, `integer`, `boolean`, `list` or `ref`),
//! `minimum`, `maximum`, `enum`, `format`, `nullable`, `items` and `to`. Every fault is reported at its position; what the fields mean
//! together (a parent's, a bound crossed) is [`super::sema`]'s. Tested,
//! with a golden diagnostic per fault.
use super::{Allowed, FieldDecl, FieldType, Format};
use crate::defs::{Check, Field, Slot, Spanned, Value};
use writfold_sources::diag::Span;
use writfold_sources::diag::suggest::{did_you_mean, suggest};

/// The keys a `[field.<key>]` table may have.
pub const KEYS: [&str; 8] = [
    "type", "minimum", "maximum", "enum", "format", "nullable", "items", "to",
];

/// A table a schema takes: its first segment, how many segments its
/// header has, and how to write it.
pub(super) type Takes = (&'static str, usize, &'static str);

/// Report every table that is not one the schema takes, at its header.
/// `false` when one was reported.
pub(super) fn tables(c: &mut Check<'_>, takes: &[Takes]) -> bool {
    let heads: Vec<(String, String, usize, Span)> = c
        .doc
        .tables
        .iter()
        .map(|t| {
            let first = t.path.first().map_or(String::new(), |p| p.value.clone());
            (first, t.name(), t.path.len(), t.header)
        })
        .collect();
    let names: Vec<&str> = takes.iter().map(|t| t.0).collect();
    let mut fine = true;
    for (first, name, len, span) in heads {
        let what = c.what;
        let d = match takes.iter().find(|t| t.0 == first) {
            None => {
                let why = format!("unknown table `[{name}]` in {what}");
                let d = c.error("key.unknown", Some(span), why);
                d.label("not a table of this file");
                match did_you_mean(&suggest(&first, &names), '`') {
                    Some(help) => d.help(help),
                    None => d.help(format!("remove it, or write {}", takes[0].2)),
                };
                fine = false;
                continue;
            }
            Some(take) if take.1 == len => continue,
            Some(take) => take,
        };
        let why = format!("`[{name}]` is not a table of {what}");
        c.error("key.unknown", Some(span), why)
            .label("wrong shape")
            .help(format!("write {}", d.2));
        fine = false;
    }
    fine
}

/// Every `[field.<key>]` table, read; `None` when one has a fault.
pub(super) fn fields(c: &mut Check<'_>) -> Option<Vec<FieldDecl>> {
    let heads: Vec<(usize, Spanned<String>, Span)> = c
        .doc
        .tables
        .iter()
        .enumerate()
        .filter(|(_, t)| t.path.len() == 2 && t.path[0].value == "field")
        .map(|(i, t)| (i, t.path[1].clone(), t.header))
        .collect();
    let mut out = Vec::new();
    let mut fine = true;
    for (at, key, header) in heads {
        if !is_key(&key.value) {
            let why = format!("{:?} is not a key name", key.value);
            c.error("value.form", Some(key.span), why)
                .label("not a key name")
                .help("use letters, digits, `_` and `-`".into());
            fine = false;
            continue;
        }
        match c.within(at, "a field", |c| field(c, key, header)).flatten() {
            Some(f) => out.push(f),
            None => fine = false,
        }
    }
    fine.then_some(out)
}

pub(crate) fn is_key(word: &str) -> bool {
    !word.is_empty()
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn field(c: &mut Check<'_>, key: Spanned<String>, header: Span) -> Option<FieldDecl> {
    c.unknown_keys(&KEYS, &KEYS, "not a field key");
    let ty = ty(c, header);
    let minimum = bound(c, "minimum");
    let maximum = bound(c, "maximum");
    let allowed = allowed(c);
    let format = format(c);
    let nullable = match c.flag("nullable") {
        Field::Absent => Some(None),
        Field::Bad => None,
        Field::Got(b) => Some(b.value.then_some(b.span)),
    };
    let items = items(c, ty.as_ref());
    let ends: (fn(&str) -> bool, &str) = (super::names::is_qname, "a kind name");
    let to = super::decl::words(c, "to", ends, false);
    Some(FieldDecl {
        key,
        header,
        ty: ty?,
        minimum: minimum?,
        maximum: maximum?,
        allowed: allowed?,
        format: format?,
        nullable: nullable?,
        items: items?,
        to: to?,
        via: None,
    })
}

/// `type`: required, one of the five words.
fn ty(c: &mut Check<'_>, header: Span) -> Option<Spanned<FieldType>> {
    let given = match c.text("type") {
        Field::Absent => {
            let why = "a field needs `type`".to_owned();
            c.error("key.missing", Some(header), why)
                .help("add a line: type = \"string\"".into());
            return None;
        }
        Field::Bad => return None,
        Field::Got(given) => given,
    };
    let Some(ty) = FieldType::of(given.str()) else {
        let why = format!("{:?} is not a field type", given.str());
        let set = FieldType::WORDS;
        c.unknown_value(given.span, why, "not a type", given.str(), &set, '"');
        return None;
    };
    Some(Spanned {
        value: ty,
        span: given.span,
    })
}

/// `items`: one of the four words, and a list has it; `Some(None)` when
/// absent.
fn items(c: &mut Check<'_>, ty: Option<&Spanned<FieldType>>) -> Option<Option<Spanned<FieldType>>> {
    let given = match c.text("items") {
        Field::Absent => {
            let Some(ty) = ty.filter(|t| t.value == FieldType::List) else {
                return Some(None);
            };
            let why = "a list needs `items`".to_owned();
            c.error("key.missing", Some(ty.span), why)
                .help("add a line: items = \"string\"".into());
            return None;
        }
        Field::Bad => return None,
        Field::Got(given) => given,
    };
    let of = FieldType::of(given.str()).filter(|t| *t != FieldType::List);
    let Some(item) = of else {
        let why = format!("{:?} is not an item type", given.str());
        let set = FieldType::ITEMS;
        c.unknown_value(given.span, why, "not an item type", given.str(), &set, '"');
        return None;
    };
    Some(Some(Spanned {
        value: item,
        span: given.span,
    }))
}

/// `format`: one of the three words; `Some(None)` when absent.
fn format(c: &mut Check<'_>) -> Option<Option<Spanned<Format>>> {
    let given = match c.text("format") {
        Field::Absent => return Some(None),
        Field::Bad => return None,
        Field::Got(given) => given,
    };
    let Some(form) = Format::of(given.str()) else {
        let why = format!("{:?} is not a format", given.str());
        let set = Format::WORDS;
        c.unknown_value(given.span, why, "not a format", given.str(), &set, '"');
        return None;
    };
    Some(Some(Spanned {
        value: form,
        span: given.span,
    }))
}

/// `minimum` or `maximum`: an integer; `Some(None)` when absent.
fn bound(c: &mut Check<'_>, key: &str) -> Option<Option<Spanned<i64>>> {
    match c.int(key, (i64::MIN, i64::MAX), 0) {
        Field::Absent => Some(None),
        Field::Bad => None,
        Field::Got(n) => Some(Some(n)),
    }
}

/// `enum`: strings or integers, at least one, none twice.
fn allowed(c: &mut Check<'_>) -> Option<Option<Vec<Spanned<Allowed>>>> {
    let ints = match c.doc.get("enum").map(|e| &e.value) {
        Some(Slot::Value(Spanned {
            value: Value::Ints(items),
            ..
        })) => Some(items.clone()),
        _ => None,
    };
    let items: Vec<Spanned<Allowed>> = match ints {
        Some(items) => items
            .into_iter()
            .map(|i| Spanned {
                value: Allowed::Int(i.value),
                span: i.span,
            })
            .collect(),
        None => match c.list("enum") {
            Field::Absent => return Some(None),
            Field::Bad => return None,
            Field::Got(list) if list.value.is_empty() => {
                let why = "`enum` is empty".to_owned();
                c.error("key.range", Some(list.span), why)
                    .label("empty")
                    .help("list the values the key may take, or remove `enum`".into());
                return None;
            }
            Field::Got(list) => list
                .value
                .into_iter()
                .map(|t| Spanned {
                    value: Allowed::Text(t.value.text),
                    span: t.span,
                })
                .collect(),
        },
    };
    let mut fine = true;
    for (i, item) in items.iter().enumerate() {
        if items[..i].iter().any(|e| e.value == item.value) {
            let why = format!("{} is in `enum` twice", item.value.shown());
            c.error("value.twice", Some(item.span), why)
                .label("given again");
            fine = false;
        }
    }
    fine.then_some(Some(items))
}
