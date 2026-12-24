//! What a gate run is about (#1215,
//! `docs/rfcs/2026-12-24-gate-about.md`): the values a caller gives with
//! `--about NAME=VALUE` for the names a definition declares, what a receipt
//! records of them, and the words that show them.
//!
//! A text value is one line, recorded as given. Nothing here goes through a
//! shell, and nothing is shortened: a value is taken as it is or refused. No
//! refusal prints a value, which may be a secret. Files are read in
//! [`super::about_given`]; a reader's and a statement's subject are in
//! [`super::about_named`].
//!
//! Which receipt is bound to which subject is the kernel's
//! ([`writfold_core::gate::subject`]); this module digests.
pub use super::about_given::{Given, Loaded, again, load, read, usage};
pub use super::about_named::{Asked, Named, stated};
use super::def::Definition;
use super::receipt::{canonical, sha};
use crate::emit::shell_word;
use crate::error::{KbError, Result};
use serde_json::{Map, Value as Json, json};
use std::collections::BTreeMap;
use writfold_core::gate::subject;

/// The most bytes of a text value.
const MAX_TEXT: usize = 256;

/// What a receipt or a statement records for one name.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Value {
    Text(String),
    File {
        /// The path in the subject repository, else the file's name alone.
        file: String,
        bytes: u64,
        digest: String,
    },
}

/// The recorded values by name.
pub type Values = BTreeMap<String, Value>;

/// `--about NAME=VALUE` flags, split at the first `=`.
pub type Flags = Vec<(String, String)>;

pub(super) fn refused(why: String) -> KbError {
    KbError::Refused(why)
}

/// The flags as names and values, each name once.
pub fn split(flags: &[String]) -> Result<Flags> {
    let mut out: Flags = Vec::new();
    for flag in flags {
        let slug = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        let (name, value) = flag
            .split_once('=')
            .filter(|(name, _)| !name.is_empty() && name.chars().all(slug))
            .ok_or_else(|| {
                refused("--about takes NAME=VALUE, the name as the gate declares it".into())
            })?;
        if out.iter().any(|(n, _)| n == name) {
            return Err(refused(format!("--about {name} is given twice")));
        }
        out.push((name.to_owned(), value.to_owned()));
    }
    Ok(out)
}

/// The secrets the environment holds, by the names it gives them.
fn known_secrets() -> Vec<String> {
    let vars = std::env::vars_os()
        .filter_map(|(n, v)| Some((n.into_string().ok()?, v.into_string().ok()?)));
    crate::report::secret_values(vars)
}

/// Why `value` is not a text value, if it is not.
fn text_fault(value: &str) -> Option<&'static str> {
    if value.is_empty() || value.len() > MAX_TEXT || value.chars().any(char::is_control) {
        Some("is not one line of at most 256 bytes without control characters")
    } else if value.trim() != value {
        Some("has white space at an end")
    } else if value.starts_with('-') {
        Some("starts with -, and could be read as an option")
    } else if crate::report::secret_shaped(value)
        || known_secrets().iter().any(|s| value.contains(s.as_str()))
    {
        Some("reads as a secret, and would be written into a tracked receipt")
    } else {
        None
    }
}

pub(super) fn check_text(name: &str, value: &str) -> Result<String> {
    match text_fault(value) {
        None => Ok(value.to_owned()),
        Some(why) => Err(refused(format!("--about {name}: the value {why}"))),
    }
}

/// The declared names, text ones first.
pub fn names(d: &Definition) -> impl Iterator<Item = &String> {
    d.about.iter().chain(&d.about_files)
}

/// `--about pr=VALUE --about brief=FILE`, with the text values of `values`
/// where there are some, each word ready for a shell.
pub fn flags(d: &Definition, values: Option<&Values>) -> String {
    let mut out = String::new();
    for name in &d.about {
        match values.and_then(|v| v.get(name)) {
            Some(Value::Text(text)) => out.push_str(&flag(name, text)),
            _ => out.push_str(&format!(" --about {name}=VALUE")),
        }
    }
    for name in &d.about_files {
        out.push_str(&format!(" --about {name}=FILE"));
    }
    out
}

/// ` --about NAME=VALUE` with the word quoted when a shell would change it.
/// A `#` inside a word is not a comment, and a name starts the word.
fn flag(name: &str, value: &str) -> String {
    let word = format!("{name}={value}");
    let plain = word
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"-_./:@,=+#".contains(&b));
    let word = if plain { word } else { shell_word(&word) };
    format!(" --about {word}")
}

/// The flags of the text values alone, for a verb that names a subject.
pub fn text_flags(d: &Definition, values: &Values) -> String {
    (d.about.iter())
        .filter_map(|name| match values.get(name) {
            Some(Value::Text(text)) => Some(flag(name, text)),
            _ => None,
        })
        .collect()
}

/// `pr=org/repo#12`: the subject by its text values, in declared order.
pub fn label(d: &Definition, values: &Values) -> String {
    let words: Vec<String> = (d.about.iter())
        .filter_map(|name| match values.get(name) {
            Some(Value::Text(text)) => Some(format!("{name}={text}")),
            _ => None,
        })
        .collect();
    words.join(" ")
}

/// The first twelve hex digits of a digest, as rows show it.
pub fn short(digest: &str) -> &str {
    let d = digest.strip_prefix("sha256:").unwrap_or(digest);
    d.get(..12).unwrap_or(d)
}

/// `pr=org/repo#12 brief=sha256:3f2a9c41d0b2`: the subject and the state.
pub fn shown(d: &Definition, values: &Values) -> String {
    let words: Vec<String> = names(d)
        .filter_map(|name| {
            values.get(name).map(|value| match value {
                Value::Text(text) => format!("{name}={text}"),
                Value::File { digest, .. } => format!("{name}=sha256:{}", short(digest)),
            })
        })
        .collect();
    words.join(" ")
}

/// The recorded files, as the kernel compares them.
pub fn files(values: &Values) -> Vec<subject::File> {
    (values.iter())
        .filter_map(|(name, value)| match value {
            Value::File { digest, .. } => Some(subject::File {
                name: name.as_bytes().to_vec(),
                digest: digest.as_bytes().to_vec(),
            }),
            Value::Text(_) => None,
        })
        .collect()
}

/// The text values alone.
pub fn texts(values: &Values) -> Values {
    let mut out = values.clone();
    out.retain(|_, v| matches!(v, Value::Text(_)));
    out
}

/// The `about` object of a receipt or a statement.
pub fn to_json(values: &Values) -> Json {
    let entries = values.iter().map(|(name, value)| {
        let value = match value {
            Value::Text(text) => json!({"text": text}),
            Value::File {
                file,
                bytes,
                digest,
            } => json!({"file": file, "bytes": bytes, "digest": digest}),
        };
        (name.clone(), value)
    });
    Json::Object(entries.collect::<Map<String, Json>>())
}

fn line_at(value: &Json, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Json::as_str)
        .filter(|t| !t.is_empty() && !t.contains(['\n', '\r']))
        .map(str::to_owned)
}

fn parse_value(value: &Json) -> Option<Value> {
    match value.as_object()?.len() {
        1 => line_at(value, "text").map(Value::Text),
        3 => Some(Value::File {
            file: line_at(value, "file")?,
            bytes: value.get("bytes")?.as_u64()?,
            digest: line_at(value, "digest")?,
        }),
        _ => None,
    }
}

/// The `about` key of a filing: absent, or names with their values.
pub fn parse(value: &Json) -> std::result::Result<Option<Values>, String> {
    let Some(about) = value.get("about") else {
        return Ok(None);
    };
    let wrong = || "about is not names with a text or a file each".to_owned();
    // Empty on a statement about a gate of files alone: it has one subject.
    let map = about.as_object().ok_or_else(wrong)?;
    map.iter()
        .map(|(name, v)| Ok((name.clone(), parse_value(v).ok_or_else(wrong)?)))
        .collect::<std::result::Result<Values, String>>()
        .map(Some)
}

/// The bytes the kernel tells subjects apart by
/// ([`writfold_core::gate::subject::same`]): the digest of the declared
/// names and their text values. Empty, and so bound to nothing, when a
/// filing recorded no values or other text names than `d` declares. Under a
/// definition that declares none, whatever was recorded is not empty.
pub fn subject_digest(d: &Definition, values: Option<&Values>) -> Vec<u8> {
    digest_under(d.declares_about(), &d.about, values)
}

fn digest_under(declared: bool, names: &[String], values: Option<&Values>) -> Vec<u8> {
    let Some(values) = values else {
        return Vec::new();
    };
    let whole = |v: &Values| sha(canonical(&to_json(v)).as_bytes()).into_bytes();
    if !declared {
        return whole(values);
    }
    let text = texts(values);
    let same = text.len() == names.len() && names.iter().all(|n| text.contains_key(n));
    if same { whole(&text) } else { Vec::new() }
}

/// What a filing is bound against: the names `d` declares and the subject
/// asked about.
pub struct Binding {
    declared: bool,
    names: Vec<String>,
    /// [`subject_digest`] of the subject asked about; empty binds nothing
    /// under a definition that declares a name.
    wanted: Vec<u8>,
}

impl Binding {
    /// A gate or a delivery check that declares nothing.
    pub fn none() -> Self {
        Self {
            declared: false,
            names: Vec::new(),
            wanted: Vec::new(),
        }
    }

    /// `d`, asked about the subject with this digest.
    pub fn of(d: &Definition, wanted: Vec<u8>) -> Self {
        Self {
            declared: d.declares_about(),
            names: d.about.clone(),
            wanted,
        }
    }

    fn recorded(&self, values: Option<&Values>) -> Vec<u8> {
        digest_under(self.declared, &self.names, values)
    }

    /// Whether a filing of this run that recorded `values` is bound, when
    /// it is about the same repository (and record) or not
    /// ([`writfold_core::gate::subject::bound`]).
    pub fn binds(&self, same_subject: bool, values: Option<&Values>) -> bool {
        let recorded = self.recorded(values);
        subject::bound(
            true,
            same_subject,
            self.declared,
            &recorded,
            &self.wanted,
            true,
        )
    }
}
