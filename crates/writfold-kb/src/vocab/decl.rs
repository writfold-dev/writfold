//! The readers of an asset kind and a relation (`kb lint` and every verb
//! that reads the vocabulary): each reports every fault of its file at its
//! position and returns the declaration only when there is none. Tested
//! with a golden diagnostic per fault; no decision is made here.
use super::{Decl, KIND_SCHEMA, Kind, RELATION_SCHEMA, Relation, Words};
use crate::defs::{Check, Field};
use crate::gate::def_check::schema;
use crate::write::is_slug;
use writfold_core::diag::{Report, Span};

const KIND_KEYS: [&str; 5] = ["schema", "kind", "description", "lifecycle", "required"];
const RELATION_KEYS: [&str; 6] = [
    "schema",
    "relation",
    "description",
    "from",
    "to",
    "lifecycle",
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
pub(super) fn lifecycle(c: &mut Check<'_>) -> Option<Option<String>> {
    let v = match c.text("lifecycle") {
        Field::Absent => return Some(None),
        Field::Bad => return None,
        Field::Got(v) => v,
    };
    if !is_slug(v.str()) {
        let why = format!("lifecycle {:?} is not a slug", v.str());
        c.error("value.form", Some(v.span), why)
            .label("not a lifecycle name");
        return None;
    }
    Some(Some(v.value.text))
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
fn words(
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
    fine.then_some(Some(Words { words: seen, line }))
}

/// Every fault of one kind declaration, or the declaration.
pub fn kind(text: &str, stem: &str, shown: &str) -> Result<Kind, Report> {
    let mut c = Check::read(shown, text, "an asset kind declaration");
    c.unknown_keys(&KIND_KEYS, &KIND_KEYS, "not an asset kind key");
    schema(&mut c, KIND_SCHEMA);
    let name = name(&mut c, "kind", stem);
    let description = description(&mut c);
    let lifecycle = lifecycle(&mut c);
    let required = words(&mut c, "required", (is_key, "a key name"), true);
    let at = Decl {
        path: shown.to_owned(),
        line: key_line(&c, "kind"),
    };
    let built = (|| {
        Some(Kind {
            name: name?,
            description: description?,
            lifecycle: lifecycle?,
            required: required?.map(|w| w.words).unwrap_or_default(),
            at,
        })
    })();
    c.finish(built)
}

/// Every fault of one relation declaration, or the declaration.
pub fn relation(text: &str, stem: &str, shown: &str) -> Result<Relation, Report> {
    let mut c = Check::read(shown, text, "a relation declaration");
    c.unknown_keys(&RELATION_KEYS, &RELATION_KEYS, "not a relation key");
    schema(&mut c, RELATION_SCHEMA);
    let name = name(&mut c, "relation", stem);
    let description = description(&mut c);
    let ends: (fn(&str) -> bool, &str) = (is_slug, "a kind name");
    let from = words(&mut c, "from", ends, false);
    let to = words(&mut c, "to", ends, false);
    let lifecycle = lifecycle(&mut c);
    let at = Decl {
        path: shown.to_owned(),
        line: key_line(&c, "relation"),
    };
    let built = (|| {
        Some(Relation {
            name: name?,
            description: description?,
            from: from?,
            to: to?,
            lifecycle: lifecycle?,
            at,
        })
    })();
    c.finish(built)
}
