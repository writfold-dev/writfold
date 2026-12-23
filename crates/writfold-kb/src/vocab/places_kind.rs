//! The places a kind adds to an asset (#283): the `required` keys and the
//! typed `[field.<key>]` tables of the kind and of every kind above it
//! (`is_a`), each a place of law V; and the chain itself, untyped when it
//! does not read to a root. A value's shape is read from the raw JSON
//! (a boolean is not hidden, as it is from [`Rec::field`]) and judged by
//! [`writfold_core::vocab::valued`]: `null` where the field allows it, and
//! [`writfold_core::vocab::typed`] for the rest. Tested IO.
use super::places::{Place, dir};
use super::{Allowed, Decl, FieldDecl, FieldType, Kind, Parsed, Vocabulary};
use crate::index::query::Rec;
use serde_json::Value;
use writfold_core::account::search;
use writfold_core::guard::Fact;
use writfold_core::vocab::{Seen, Shape, placed, typed, valued};

type Raw = Option<Value>;

/// Every place of the kind at `at` in `v.kinds.files`, and of its
/// ancestors.
pub fn of(v: &Vocabulary, rec: &Rec, at: usize) -> Vec<Place> {
    let (chain, whole) = v.chain(at);
    let raw: Raw = serde_json::from_str(&rec.extra).ok();
    let files: Vec<&Parsed<Kind>> = chain.iter().filter_map(|i| v.kinds.files.get(*i)).collect();
    let typed_keys: Vec<&str> = (files.iter())
        .filter_map(|f| f.value.as_ref().ok())
        .flat_map(|k| k.fields.iter().map(|f| f.key.value.as_str()))
        .collect();
    let mut out = Vec::new();
    let own = files.first().map(|f| f.qname()).unwrap_or_default();
    for file in &files {
        let Ok(kind) = &file.value else { continue };
        let from = (own.as_str(), file.qname());
        out.extend(required((&raw, &typed_keys), kind, &from));
        out.extend(fields(&raw, (kind, file)));
    }
    if !whole {
        let why = format!("kind {own} cannot be told: its `is_a` chain does not read to a root");
        let at = files.first().and_then(|f| f.value.as_ref().ok());
        out.push(Place {
            name: "kind",
            word: own.clone(),
            fit: placed(Fact::Met, Fact::Unknown),
            why,
            at: at.map_or_else(|| dir(super::KINDS), |k| k.at.clone()),
        });
    }
    out
}

/// The keys a field of the chain of the kind at `at` declares: for these
/// a boolean is a value.
pub(crate) fn typed_keys(v: &Vocabulary, at: usize) -> Vec<String> {
    let (chain, _) = v.chain(at);
    (chain.iter().filter_map(|i| v.kinds.files.get(*i)))
        .filter_map(|f| f.value.as_ref().ok())
        .flat_map(|k| k.fields.iter().map(|f| f.key.value.clone()))
        .collect()
}

/// `required` keys of a kind: each present ([`super::live::present`],
/// the presence `has:` reads too), or a misfit.
fn required((raw, typed_keys): (&Raw, &[&str]), kind: &Kind, from: &(&str, String)) -> Vec<Place> {
    let (own, here) = (from.0, &from.1);
    let mut out = Vec::new();
    for key in &kind.required {
        let typed = typed_keys.contains(&key.as_str());
        let there = super::live::present(raw.as_ref(), key, typed);
        let fit = placed(Fact::Met, search(true, there));
        let via = match own == here {
            true => String::new(),
            false => format!(", from kind {here}"),
        };
        out.push(Place {
            name: "required",
            word: key.clone(),
            fit,
            why: format!("kind {own} requires {key}{via}, and this asset has none"),
            at: kind.at.clone(),
        });
    }
    out
}

pub(crate) fn seen(value: &Value) -> Seen {
    match value {
        Value::String(_) => Seen::Text,
        Value::Bool(_) => Seen::Bool,
        Value::Null => Seen::Null,
        Value::Number(n) => n.as_i64().map_or(Seen::Other, Seen::Int),
        _ => Seen::Other,
    }
}

fn shape(f: &FieldDecl) -> Shape {
    let bound = |b: &Option<crate::defs::Spanned<i64>>| b.as_ref().map(|b| b.value);
    match f.ty.value {
        FieldType::String if f.allowed.is_some() || f.format.is_some() => Shape::OneOf,
        FieldType::String => Shape::Text,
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

/// What a field takes, in words.
fn takes(f: &FieldDecl) -> String {
    let null = if f.nullable.is_some() { " or null" } else { "" };
    format!("{}{null}", takes_a_value(f))
}

fn takes_a_value(f: &FieldDecl) -> String {
    let list = || {
        let all = f.allowed.iter().flatten().map(|a| a.value.shown());
        all.collect::<Vec<_>>().join(", ")
    };
    let (low, high) = (&f.minimum, &f.maximum);
    match (f.ty.value, &f.allowed) {
        (FieldType::String, None) => {
            let form = f.format.as_ref().map(|form| form.value.takes());
            form.unwrap_or("a string").to_owned()
        }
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

/// One place for each declared field the record has a value for.
fn fields(raw: &Raw, (kind, file): (&Kind, &Parsed<Kind>)) -> Vec<Place> {
    let mut out = Vec::new();
    for f in &kind.fields {
        let value = raw.as_ref().and_then(|r| r.get(&f.key.value));
        let (read, text) = match (raw, value) {
            (None, _) => (Seen::Unread, None),
            (_, None) => continue,
            (_, Some(v)) => (seen(v), v.as_str()),
        };
        let nullable = f.nullable.is_some();
        let mut facts = vec![valued(nullable, &shape(f), &read, among(f, text))];
        if let (Seen::Int(n), FieldType::Integer, Some(all)) = (read, f.ty.value, &f.allowed) {
            let hit = all.iter().any(|a| a.value == Allowed::Int(n));
            facts.push(typed(&Shape::OneOf, &Seen::Text, hit));
        }
        let shown = value.map_or_else(String::new, |v| clip(&v.to_string()));
        let why = format!(
            "field {:?} of kind {} takes {}, and this asset has {shown}",
            f.key.value,
            file.qname(),
            takes(f)
        );
        let at = Decl {
            path: kind.at.path.clone(),
            line: line_of(file, f),
        };
        for fact in facts {
            let (word, why, at) = (f.key.value.clone(), why.clone(), at.clone());
            let fit = placed(Fact::Met, fact);
            out.push(Place {
                name: "field",
                word,
                fit,
                why,
                at,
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
