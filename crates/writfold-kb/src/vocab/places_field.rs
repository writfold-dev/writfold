//! The place of each declared field a record has a value for (#283). A
//! value's shape is read from the raw JSON (a boolean is not hidden, as it
//! is from [`crate::index::query::Rec::field`]) and judged by the kernel:
//! [`writfold_core::vocab::valued`] for `null`,
//! [`writfold_core::vocab::typed`] for one value, and
//! [`writfold_core::vocab::each`] for a list's items (#940). A `ref` is
//! read as a relationship's end is. Tested IO.
use super::places::{Place, end_asset};
use super::places_kind::{Raw, seen};
use super::places_rel::end_of;
use super::{Allowed, Decl, FieldDecl, FieldType, Kind, Parsed, Vocabulary};
use rusqlite::Connection;
use serde_json::Value;
use writfold_core::guard::Fact;
use writfold_core::vocab::{Seen, Shape, each, placed, typed, valued};

/// Where a value is judged: the vocabulary, the index, and the namespace
/// of the file that declares the field.
type Cx<'a> = (&'a Vocabulary, &'a Connection, &'a str);

fn shape(f: &FieldDecl) -> Shape {
    let bound = |b: &Option<crate::defs::Spanned<i64>>| b.as_ref().map(|b| b.value);
    match f.element() {
        FieldType::String if f.allowed.is_some() || f.format.is_some() => Shape::OneOf,
        FieldType::String | FieldType::Ref | FieldType::List => Shape::Text,
        FieldType::Integer => Shape::Int(bound(&f.minimum), bound(&f.maximum)),
        FieldType::Boolean => Shape::Bool,
    }
}

/// Whether a text is one the field takes: a word of its `enum` and of its
/// `format`, whichever it declares.
fn among(f: &FieldDecl, text: Option<&str>) -> bool {
    let listed = f.allowed.as_ref().is_none_or(|all| {
        all.iter().any(|a| match &a.value {
            Allowed::Text(t) => Some(t.as_str()) == text,
            Allowed::Int(_) => false,
        })
    });
    let formed = f
        .format
        .as_ref()
        .is_none_or(|form| text.is_some_and(|text| form.value.holds(text)));
    listed && formed
}

/// What one value says (the whole value, or one item of a list): each fact
/// that must hold, and why a `ref` could not be read or found.
struct One {
    facts: Vec<Fact>,
    note: String,
}

impl One {
    fn of(fact: Fact) -> Self {
        One {
            facts: vec![fact],
            note: String::new(),
        }
    }
}

fn one(cx: Cx<'_>, f: &FieldDecl, value: Option<&Value>) -> One {
    let (read, text) = match value {
        None => (Seen::Unread, None),
        Some(v) => (seen(v), v.as_str()),
    };
    if let (FieldType::Ref, Some(text)) = (f.element(), text) {
        return named(cx, f, text.trim());
    }
    let mut out = One::of(typed(&shape(f), &read, among(f, text)));
    if let (Seen::Int(n), FieldType::Integer, Some(all)) = (read, f.element(), &f.allowed) {
        let hit = all.iter().any(|a| a.value == Allowed::Int(n));
        out.facts.push(typed(&Shape::OneOf, &Seen::Text, hit));
    }
    out
}

/// A `ref`'s text: under a `to` kind, or any asset when `to` is absent.
fn named((v, conn, ns): Cx<'_>, f: &FieldDecl, text: &str) -> One {
    let (found, fact) = match &f.to {
        Some(to) => {
            let (found, listed) = end_of((v, conn), ns, Some(to), text);
            (found.map(Some), listed)
        }
        None => match end_asset(conn, text) {
            Ok(_) => (Ok(None), Fact::Met),
            Err(why) => (Err(why), Fact::Unknown),
        },
    };
    let note = match found {
        Err(why) => format!(", and {text:?} {why}"),
        Ok(Some(kind)) => format!(", and {text:?} is a {kind}"),
        Ok(None) => String::new(),
    };
    One {
        facts: vec![fact],
        note,
    }
}

/// The facts of a list: the kernel's `each` over its items, and which item
/// is the first that does not fit, or else the first not told.
fn list(cx: Cx<'_>, f: &FieldDecl, value: &Value) -> One {
    let Some(items) = value.as_array() else {
        return One::of(each(false, &[]));
    };
    let judged: Vec<One> = items.iter().map(|item| one(cx, f, Some(item))).collect();
    let facts: Vec<Fact> = judged.iter().map(|j| each(true, &j.facts)).collect();
    let first = |fact: Fact| facts.iter().position(|x| *x == fact);
    let note = first(Fact::Unmet)
        .or_else(|| first(Fact::Unknown))
        .and_then(|at| {
            let (item, judged) = (items.get(at)?, judged.get(at)?);
            let shown = clip(&item.to_string());
            Some(format!(
                ": item {} is {shown}{}",
                at.saturating_add(1),
                judged.note
            ))
        });
    One {
        facts: vec![each(true, &facts)],
        note: note.unwrap_or_default(),
    }
}

/// The value of one field, `value` being `None` when the record could not
/// be read.
fn whole(cx: Cx<'_>, f: &FieldDecl, value: Option<&Value>) -> One {
    if let Some(Value::Null) = value {
        return One::of(valued(f.nullable.is_some(), &shape(f), &Seen::Null, false));
    }
    match (f.ty.value, value) {
        (FieldType::List, Some(value)) => list(cx, f, value),
        _ => one(cx, f, value),
    }
}

/// What a field takes, in words.
fn takes(f: &FieldDecl) -> String {
    let null = if f.nullable.is_some() { " or null" } else { "" };
    let each = match f.ty.value {
        FieldType::List => "a list, each item ",
        _ => "",
    };
    format!("{each}{}{null}", takes_a_value(f))
}

fn takes_a_value(f: &FieldDecl) -> String {
    let list = || {
        let all = f.allowed.iter().flatten().map(|a| a.value.shown());
        all.collect::<Vec<_>>().join(", ")
    };
    let (low, high) = (&f.minimum, &f.maximum);
    match (f.element(), &f.allowed) {
        (FieldType::String | FieldType::List, None) => {
            let form = f.format.as_ref().map(|form| form.value.takes());
            form.unwrap_or("a string").to_owned()
        }
        (FieldType::Ref, None) => match &f.to {
            Some(to) => format!("the name of an asset of kind {}", to.words.join(", ")),
            None => "the name of an asset".to_owned(),
        },
        (FieldType::Boolean, _) => "true or false".to_owned(),
        (_, Some(_)) => format!("one of {}", list()),
        (FieldType::Integer, None) => match (low, high) {
            (Some(l), Some(h)) => format!("an integer from {} to {}", l.value, h.value),
            (Some(l), None) => format!("an integer of at least {}", l.value),
            (None, Some(h)) => format!("an integer of at most {}", h.value),
            (None, None) => "an integer".to_owned(),
        },
    }
}

fn line_of(file: &Parsed<Kind>, f: &FieldDecl) -> u32 {
    let before = file.text.get(..f.header.start as usize).unwrap_or("");
    u32::try_from(before.matches('\n').count() + 1).unwrap_or(u32::MAX)
}

/// One place for each declared field the record has a value for (two for
/// an integer with an `enum`).
pub(super) fn of(
    (v, conn): (&Vocabulary, &Connection),
    raw: &Raw,
    (kind, file): (&Kind, &Parsed<Kind>),
) -> Vec<Place> {
    let mut out = Vec::new();
    for f in &kind.fields {
        let value = raw.as_ref().and_then(|r| r.get(&f.key.value));
        if raw.is_some() && value.is_none() {
            continue;
        }
        let judged = whole((v, conn, &file.ns), f, value);
        let shown = value.map_or_else(String::new, |v| clip(&v.to_string()));
        // A list's line names the item, not the whole array.
        let said = match (f.ty.value, value.is_some_and(Value::is_array)) {
            (FieldType::List, true) if !judged.note.is_empty() => judged.note,
            _ => format!(", and this asset has {shown}{}", judged.note),
        };
        let why = format!(
            "field {:?} of kind {} takes {}{said}",
            f.key.value,
            file.qname(),
            takes(f)
        );
        let at = Decl {
            path: kind.at.path.clone(),
            line: line_of(file, f),
        };
        for fact in judged.facts {
            out.push(Place {
                name: "field",
                word: f.key.value.clone(),
                fit: placed(Fact::Met, fact),
                why: why.clone(),
                at: at.clone(),
            });
        }
    }
    out
}

fn clip(text: &str) -> String {
    match text.chars().count() > 40 {
        true => format!("{}...", text.chars().take(40).collect::<String>()),
        false => text.to_owned(),
    }
}
