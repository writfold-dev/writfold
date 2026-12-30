//! The places a kind adds to an asset (#283): the `required` keys and the
//! typed `[field.<key>]` tables of the kind and of every kind above it
//! (`is_a`), each a place of law V; and the chain itself, untyped when it
//! does not read to a root. A field's value is judged in
//! [`super::places_field`]. Tested IO.
use super::live::Typed;
use super::places::{Place, dir};
use super::{FieldType, Kind, Parsed, Vocabulary};
use crate::index::query::Rec;
use rusqlite::Connection;
use serde_json::Value;
use writfold_core::guard::Fact;
use writfold_core::vocab::{Seen, placed};

pub(super) type Raw = Option<Value>;

/// Every place of the kind at `at` in `v.kinds.files`, and of its
/// ancestors.
pub fn of((v, conn): (&Vocabulary, &Connection), rec: &Rec, at: usize) -> Vec<Place> {
    let (chain, whole) = v.chain(at);
    let raw: Raw = serde_json::from_str(&rec.extra).ok();
    let files: Vec<&Parsed<Kind>> = chain.iter().filter_map(|i| v.kinds.files.get(*i)).collect();
    let typed_keys = keys(&files);
    let mut out = Vec::new();
    let own = files.first().map(|f| f.qname()).unwrap_or_default();
    if let Some(Ok(own_kind)) = files.first().map(|f| &f.value) {
        let af = writfold_core::vocab::graph::abstract_fit(own_kind.is_abstract, true, whole);
        if af == writfold_core::vocab::Fit::Misfit {
            out.push(Place {
                name: "kind",
                word: own.clone(),
                fit: af,
                why: format!("kind {own} is abstract and cannot be a record's own kind"),
                at: own_kind.at.clone(),
            });
        }
    }
    for file in &files {
        let Ok(kind) = &file.value else { continue };
        let from = (own.as_str(), file.qname());
        out.extend(required((&raw, &typed_keys, whole), kind, &from));
        out.extend(super::places_field::of((v, conn), &raw, (kind, file)));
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
pub(crate) fn typed_keys(v: &Vocabulary, at: usize) -> Vec<(String, Typed)> {
    let (chain, _) = v.chain(at);
    let files: Vec<_> = chain.iter().filter_map(|i| v.kinds.files.get(*i)).collect();
    keys(&files)
}

fn keys(files: &[&Parsed<Kind>]) -> Vec<(String, Typed)> {
    (files.iter())
        .filter_map(|f| f.value.as_ref().ok())
        .flat_map(|k| &k.fields)
        .map(|f| {
            let typed = match f.ty.value {
                FieldType::List => Typed::List,
                _ => Typed::Value,
            };
            (f.key.value.clone(), typed)
        })
        .collect()
}

/// `required` keys of a kind: each present ([`super::live::present`],
/// the presence `has:` reads too), or a misfit.
fn required(
    (raw, typed_keys, whole): (&Raw, &[(String, Typed)], bool),
    kind: &Kind,
    from: &(&str, String),
) -> Vec<Place> {
    let (own, here) = (from.0, &from.1);
    let mut out = Vec::new();
    for key in &kind.required {
        let typed = typed_keys.iter().find(|(k, _)| k == key);
        let typed = typed.map(|(_, typed)| *typed);
        let there = super::live::presence(raw.as_ref(), key, typed, whole);
        let fit = placed(Fact::Met, there);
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
