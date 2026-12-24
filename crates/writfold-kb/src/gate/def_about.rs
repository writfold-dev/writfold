//! The checks of `about` and `about_files` (#1215): what one run of a gate
//! is about. A name is a slug of at most 32 bytes, at most four names in
//! all, each once. Every declared name stands in `argv` as `{about.NAME}`,
//! and every `{about.NAME}` there is declared.
use super::def::CLASSES;
use super::places;
use crate::defs::{Check, Field, Slot, Spanned, Text, Value};

/// The most names a gate declares, across both keys.
const MAX_NAMES: usize = 4;
const MAX_NAME: usize = 32;

/// How the name of something that holds a secret ends.
const SECRET_ENDS: [&str; 8] = [
    "token",
    "password",
    "passwd",
    "secret",
    "key",
    "cookie",
    "credential",
    "authorization",
];

fn slug(name: &str) -> bool {
    name.len() <= MAX_NAME
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn refuse(c: &mut Check<'_>, at: &Spanned<Text>, why: String, label: &'static str) -> bool {
    c.error("value.form", Some(at.span), why).label(label);
    false
}

/// One declared name, against the ones already taken.
fn name(c: &mut Check<'_>, key: &str, name: &Spanned<Text>, taken: &[String]) -> bool {
    let text = name.str();
    if !slug(text) {
        let why =
            format!("{key} {text:?} is not a name (a-z, then a-z 0-9 _, at most {MAX_NAME} bytes)");
        refuse(c, name, why, "not a name")
    } else if SECRET_ENDS.iter().any(|end| text.ends_with(end)) {
        let why = format!(
            "{key} {text:?} reads as the name of a secret, and what a run is about is written into a tracked receipt"
        );
        refuse(c, name, why, "a secret's name")
    } else if taken.iter().any(|t| t == text) {
        let why = format!("{key} declares {text:?} a second time");
        refuse(c, name, why, "repeated")
    } else {
        true
    }
}

/// One of the two keys: its names, `None` when it is wrong.
fn names(
    c: &mut Check<'_>,
    class: &str,
    key: &'static str,
    taken: &mut Vec<String>,
) -> Option<Vec<String>> {
    let candidate = matches!(c.doc.get("subject").map(|e| &e.value),
        Some(Slot::Value(v)) if matches!(&v.value, Value::Str(t) if t.text == "candidate"));
    if candidate || !CLASSES.contains(&class) || !matches!(class, "mechanical" | "observed") {
        let why = format!("`{key}` is for mechanical and observed gates on a repository");
        return (!c.not_here(key, why, "only a repository command gate takes it")).then(Vec::new);
    }
    let list = match c.list(key) {
        Field::Absent => return Some(Vec::new()),
        Field::Bad => return None,
        Field::Got(list) => list,
    };
    let mut ok = true;
    let mut out = Vec::new();
    for item in &list.value {
        ok &= name(c, key, item, taken);
        taken.push(item.str().to_owned());
        out.push(item.str().to_owned());
    }
    if taken.len() > MAX_NAMES {
        let why = format!("`about` and `about_files` name at most {MAX_NAMES} things in all");
        c.error("value.form", Some(list.span), why)
            .label("too many names");
        ok = false;
    }
    ok.then_some(out)
}

/// Whether `argv` and the declared names are the same set.
fn placed(c: &mut Check<'_>, declared: &[String], argv: &[Spanned<Text>]) -> bool {
    let mut ok = true;
    let mut used: Vec<&str> = Vec::new();
    for arg in argv {
        for named in places::about_names(arg.str()) {
            used.push(named);
            if !declared.iter().any(|d| d == named) {
                let why =
                    format!("{{about.{named}}} names nothing `about` or `about_files` declares");
                ok = refuse(c, arg, why, "not declared");
            }
        }
    }
    for name in declared {
        if !used.iter().any(|u| u == name) {
            let why = format!(
                "{name:?} is declared and `argv` holds no {{about.{name}}}: the command would never be handed it"
            );
            c.error("value.form", None, why).label("never used");
            ok = false;
        }
    }
    ok
}

/// `about` and `about_files`, each as written.
pub(super) fn check(
    c: &mut Check<'_>,
    class: &str,
    argv: Option<&[Spanned<Text>]>,
) -> Option<(Vec<String>, Vec<String>)> {
    let mut taken = Vec::new();
    let text = names(c, class, "about", &mut taken);
    let files = names(c, class, "about_files", &mut taken);
    let (text, files) = (text?, files?);
    let Some(argv) = argv else {
        return Some((text, files));
    };
    placed(c, &taken, argv).then_some((text, files))
}
