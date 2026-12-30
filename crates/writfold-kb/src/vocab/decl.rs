//! The readers of an asset kind and a relation (`kb lint` and every verb
//! that reads the vocabulary): each reports every fault of its file at its
//! position and returns the declaration only when there is none. Tested
//! with a golden diagnostic per fault; no decision is made here.
//!
//! Both files may have tables ([`Dialect::Tables`]): a kind's
//! `[field.<key>]` ([`super::decl_field`]). They are read into the
//! declaration for the verbs that will use them; an older binary refuses
//! the keys and tables as unknown, so its places go untyped.
use super::decl_field::{fields, tables};
use super::names::is_qname;
use super::{Decl, EachFrom, KIND_SCHEMA, Kind, RELATION_SCHEMA, Relation, Words};
use crate::defs::schema;
use crate::defs::{Check, Dialect, Field, Spanned};
use writfold_sources::diag::{Report, Span};

/// The keys a kind file may have (the grammar page is held to them).
pub const KIND_KEYS: [&str; 6] = [
    "schema",
    "kind",
    "description",
    "lifecycle",
    "required",
    "is_a",
];
/// The keys a relation file may have.
pub const RELATION_KEYS: [&str; 8] = [
    "schema",
    "relation",
    "description",
    "from",
    "to",
    "pairs",
    "lifecycle",
    "each_from",
];

pub(super) fn line_of(c: &Check<'_>, span: Span) -> u32 {
    c.sink.at(span).line
}

pub(super) fn key_line(c: &Check<'_>, key: &str) -> u32 {
    c.key_span(key).map_or(1, |span| line_of(c, span))
}

/// The file's name word: a slug equal to the file's stem.
pub(super) fn name(c: &mut Check<'_>, key: &str, stem: &str) -> Option<String> {
    let add = format!("{key} = \"{stem}\"");
    let name = c.need_text(key, &add)?;
    c.named(key, &name, stem).then_some(name.value.text)
}

/// A required one-line `description`.
fn description(c: &mut Check<'_>) -> Option<String> {
    let add = "description = \"<what it is, in one line>\"";
    let d = c.need_text("description", add)?;
    if d.str().contains(['\n', '\r']) || d.str().trim().is_empty() {
        let why = "`description` must be one line of text".to_owned();
        c.error("value.form", Some(d.span), why)
            .label("empty or holds a line break");
        return None;
    }
    Some(d.value.text)
}

/// `lifecycle`, the name of a lifecycle file (a slug); `Some(None)` when
/// absent. Whether the file exists is `kb lint`'s reference check.
pub(super) fn lifecycle(c: &mut Check<'_>) -> Option<Option<Spanned<String>>> {
    let v = match c.text("lifecycle") {
        Field::Absent => return Some(None),
        Field::Bad => return None,
        Field::Got(v) => v,
    };
    if !is_qname(v.str()) {
        let why = format!("lifecycle {:?} is not a slug", v.str());
        c.error("value.form", Some(v.span), why)
            .label("not a lifecycle name");
        return None;
    }
    Some(Some(Spanned {
        value: v.value.text,
        span: v.span,
    }))
}

fn is_key(word: &str) -> bool {
    !word.is_empty()
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// An array of words: each one passes `ok`, none twice. `Some(None)`
/// when the key is absent; an empty array is `empty` (a fault where
/// writing no key means "any").
pub(super) fn words(
    c: &mut Check<'_>,
    key: &str,
    (ok, what): (fn(&str) -> bool, &str),
    empty: bool,
) -> Option<Option<Words>> {
    let list = match c.list(key) {
        Field::Absent => return Some(None),
        Field::Bad => return None,
        Field::Got(list) => list,
    };
    if list.value.is_empty() && !empty {
        let why = format!("`{key}` is empty");
        c.error("key.range", Some(list.span), why)
            .label("empty")
            .help(format!("write no `{key}` key for any"));
        return None;
    }
    let mut seen: Vec<String> = Vec::new();
    let mut fine = true;
    for item in &list.value {
        if !ok(item.str()) {
            let why = format!("{:?} is not {what}", item.str());
            c.error("value.form", Some(item.span), why)
                .label("not a name");
            fine = false;
        } else if seen.iter().any(|s| s == item.str()) {
            let why = format!("{:?} is in `{key}` twice", item.str());
            c.error("value.twice", Some(item.span), why)
                .label("given again");
            fine = false;
        }
        seen.push(item.str().to_owned());
    }
    let line = line_of(c, list.span);
    let spans = list.value.iter().map(|i| i.span).collect();
    fine.then_some(Some(Words {
        words: seen,
        line,
        spans,
    }))
}

/// `is_a`: one kind name (a string) or several (`["a", "b"]`, #1814).
/// Whether each is declared is [`super::sema`]'s.
fn is_a(c: &mut Check<'_>) -> Option<Vec<Spanned<String>>> {
    match c.doc.get("is_a").map(|e| &e.value) {
        None => Some(Vec::new()),
        Some(crate::defs::Slot::Broken) => None,
        Some(crate::defs::Slot::Value(v)) if matches!(v.value, crate::defs::Value::List(_)) => {
            let w = words(c, "is_a", (is_qname, "a kind name"), false)??;
            Some(
                w.words
                    .into_iter()
                    .zip(w.spans)
                    .map(|(value, span)| Spanned { value, span })
                    .collect(),
            )
        }
        Some(_) => {
            let v = match c.text("is_a") {
                Field::Absent => return Some(Vec::new()),
                Field::Bad => return None,
                Field::Got(v) => v,
            };
            if !is_qname(v.str()) {
                let why = format!("`is_a` {:?} is not a slug", v.str());
                c.error("value.form", Some(v.span), why)
                    .label("not a kind name");
                return None;
            }
            Some(vec![Spanned {
                value: v.value.text,
                span: v.span,
            }])
        }
    }
}

/// Every fault of one kind declaration, or the declaration.
pub fn kind(text: &str, stem: &str, shown: &str) -> Result<Kind, Report> {
    let what = "an asset kind declaration";
    let mut c = Check::read_in(shown, text, what, Dialect::Tables);
    c.unknown_keys(&KIND_KEYS, &KIND_KEYS, "not an asset kind key");
    let known = tables(&mut c, &[("field", 2, "[field.<key>]")]);
    schema(&mut c, KIND_SCHEMA);
    let name = name(&mut c, "kind", stem);
    let description = description(&mut c);
    let lifecycle = lifecycle(&mut c);
    let required = words(&mut c, "required", (is_key, "a key name"), true);
    let is_a = is_a(&mut c);
    let fields = fields(&mut c);
    let at = Decl {
        path: shown.to_owned(),
        line: key_line(&c, "kind"),
    };
    let built = (|| {
        let required = required?;
        let lifecycle = lifecycle?;
        known.then_some(())?;
        Some(Kind {
            name: name?,
            description: description?,
            is_abstract: false,
            is_extend: false,
            lifecycle_at: lifecycle.as_ref().map(|l| l.span),
            lifecycle: lifecycle.map(|l| l.value),
            is_a: is_a?,
            required_at: required.as_ref().map_or_else(Vec::new, |w| w.spans.clone()),
            required: required.map(|w| w.words).unwrap_or_default(),
            fields: fields?,
            at,
        })
    })();
    c.finish(built)
}

/// `each_from`: one of three words; `Some(None)` when absent.
fn each_from(c: &mut Check<'_>) -> Option<Option<Spanned<EachFrom>>> {
    let v = match c.text("each_from") {
        Field::Absent => return Some(None),
        Field::Bad => return None,
        Field::Got(v) => v,
    };
    let Some(each) = EachFrom::of(v.str()) else {
        let why = format!("`each_from` {:?} is not one of the three words", v.str());
        let set = EachFrom::WORDS;
        c.unknown_value(v.span, why, "not a count", v.str(), &set, '"');
        return None;
    };
    Some(Some(Spanned {
        value: each,
        span: v.span,
    }))
}

/// Every fault of one relation declaration, or the declaration.
pub fn relation(text: &str, stem: &str, shown: &str) -> Result<Relation, Report> {
    let mut c = Check::read(shown, text, "a relation declaration");
    c.unknown_keys(&RELATION_KEYS, &RELATION_KEYS, "not a relation key");
    let each_from = each_from(&mut c);
    schema(&mut c, RELATION_SCHEMA);
    let name = name(&mut c, "relation", stem);
    let description = description(&mut c);
    let ends: (fn(&str) -> bool, &str) = (is_qname, "a kind name");
    let from = words(&mut c, "from", ends, false);
    let to = words(&mut c, "to", ends, false);
    let pairs = super::decl_pairs::pairs(&mut c);
    let lifecycle = lifecycle(&mut c);
    let at = Decl {
        path: shown.to_owned(),
        line: key_line(&c, "relation"),
    };
    let built = (|| {
        let lifecycle = lifecycle?;
        Some(Relation {
            name: name?,
            description: description?,
            from: from?,
            to: to?,
            pairs: pairs?,
            lifecycle_at: lifecycle.as_ref().map(|l| l.span),
            lifecycle: lifecycle.map(|l| l.value),
            each_from: each_from?,
            each_to: None,
            acyclic: None,
            at,
        })
    })();
    c.finish(built)
}
