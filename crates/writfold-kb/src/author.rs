//! The one reader and writer of `author` (and `by` witness interpretation)
//! in `writfold-kb` (#1846, RFC `docs/rfcs/2026-12-26-who-said-it.md`).
//!
//! Only five `(kind, witness)` pairs are valid:
//! - `("model", "harness")` -> [`Witness::Harness`]
//! - `("model", "marker")` -> [`Witness::Marker`]
//! - `("operator", "answer")` -> [`Witness::Answer`]
//! - `("operator", "typed")` -> [`Witness::Typed`]
//! - `("unwitnessed", "none")` -> [`Witness::None`]
//!
//! Every other pair is refused by [`Stamp::from_json`]. On read, an unreadable
//! `"author"` reads as `unwitnessed`; a legacy record with no `"author"` key
//! reads as `model` with `marker` when it carries a non-empty `"session"`, else
//! `unwitnessed`. Never derives an author from `--by` text.
pub mod keeping;
pub mod policy;

use crate::workspace::Workspace;
use serde_json::{Value, json};
use writfold_core::author::{self, Act, Author, Class, Policy, Witness};

/// Records that survived Law W's authorship filter ([`taken`]).
///
/// Only [`taken`] constructs a `Taken<T>`, so fold callers cannot forget to
/// filter by [`writfold_core::author::counts`].
#[derive(Clone, Debug)]
pub struct Taken<T>(Vec<T>);

impl<T> Taken<T> {
    pub fn items(&self) -> &[T] {
        &self.0
    }

    pub fn into_inner(self) -> Vec<T> {
        self.0
    }
}

/// Filter `items` through [`writfold_core::author::counts`] under `policy`.
pub fn taken<T>(
    policy: &Policy,
    items: Vec<T>,
    classify: impl Fn(&T) -> (Act, Witness),
) -> Taken<T> {
    let kept = items
        .into_iter()
        .filter(|item| {
            let (act, witness) = classify(item);
            author::counts(policy, act, witness)
        })
        .collect();
    Taken(kept)
}

/// A record's author stamp, written alongside `by` in create-only filings.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Stamp {
    pub witness: Witness,
    pub session: Option<String>,
    pub agent: Option<String>,
    pub model: Option<String>,
}

impl Stamp {
    /// Nobody vouches.
    pub fn unwitnessed() -> Self {
        Self {
            witness: Witness::None,
            session: None,
            agent: None,
            model: None,
        }
    }

    /// Model filing via `$WRITFOLD_SESSION` hook marker.
    pub fn marker(session: String) -> Self {
        Self {
            witness: Witness::Marker,
            session: Some(session),
            agent: None,
            model: None,
        }
    }

    /// Model filing through a harness tool call.
    pub fn harness(session: Option<String>, agent: Option<String>, model: Option<String>) -> Self {
        Self {
            witness: Witness::Harness,
            session,
            agent,
            model,
        }
    }

    /// Operator answered yes on a confirmation box.
    pub fn answer() -> Self {
        Self {
            witness: Witness::Answer,
            session: None,
            agent: None,
            model: None,
        }
    }

    /// Operator typed the command line themselves.
    pub fn typed() -> Self {
        Self {
            witness: Witness::Typed,
            session: None,
            agent: None,
            model: None,
        }
    }

    /// Resolve the filing stamp for a write in `ws`:
    /// 1. Host-vouched in-process witness (`Harness`, `Answer`, `Typed`),
    /// 2. `$WRITFOLD_SESSION` marker (`Marker`),
    /// 3. Otherwise `unwitnessed`. Never reads `--by`.
    pub fn for_workspace(ws: &Workspace) -> Self {
        if let Some(w) = &ws.seat.witness {
            return Self {
                witness: w.witness,
                session: w.session.clone(),
                agent: w.agent.clone(),
                model: w.model.clone(),
            };
        }
        match &ws.seat.session {
            Some(session) if !session.is_empty() => Self::marker(session.clone()),
            _ => Self::unwitnessed(),
        }
    }

    /// The core kernel's [`Author`] for this stamp's witness.
    pub fn author(&self) -> Author {
        author::author(self.witness)
    }

    pub fn kind_str(&self) -> &'static str {
        match self.author() {
            Author::Model => "model",
            Author::Operator => "operator",
            Author::Unwitnessed => "unwitnessed",
        }
    }

    pub fn witness_str(&self) -> &'static str {
        match self.witness {
            Witness::Harness => "harness",
            Witness::Marker => "marker",
            Witness::Answer => "answer",
            Witness::Typed => "typed",
            Witness::None => "none",
        }
    }

    /// Serialize to the RFC JSON object form.
    pub fn to_json(&self) -> Value {
        let mut obj = json!({
            "kind": self.kind_str(),
            "witness": self.witness_str(),
        });
        if let Value::Object(map) = &mut obj {
            if let Some(s) = &self.session {
                map.insert("session".into(), json!(s));
            }
            if let Some(a) = &self.agent {
                map.insert("agent".into(), json!(a));
            }
            if let Some(m) = &self.model {
                map.insert("model".into(), json!(m));
            }
        }
        obj
    }

    /// Parse one `"author"` JSON object; accepts ONLY the five valid
    /// `(kind, witness)` pairs and refuses every other pair.
    pub fn from_json(value: &Value) -> Result<Self, String> {
        let obj = value
            .as_object()
            .ok_or_else(|| "author must be a JSON object".to_owned())?;
        let kind = obj
            .get("kind")
            .and_then(Value::as_str)
            .ok_or_else(|| "author.kind missing".to_owned())?;
        let witness_word = obj
            .get("witness")
            .and_then(Value::as_str)
            .ok_or_else(|| "author.witness missing".to_owned())?;
        let witness = match (kind, witness_word) {
            ("model", "harness") => Witness::Harness,
            ("model", "marker") => Witness::Marker,
            ("operator", "answer") => Witness::Answer,
            ("operator", "typed") => Witness::Typed,
            ("unwitnessed", "none") => Witness::None,
            _ => {
                return Err(format!("invalid author pair ({kind:?}, {witness_word:?})"));
            }
        };
        let opt = |key: &str| {
            obj.get(key)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        Ok(Self {
            witness,
            session: opt("session"),
            agent: opt("agent"),
            model: opt("model"),
        })
    }

    /// Read the author of any JSON record:
    /// - valid `"author"` object -> that stamp
    /// - invalid/unreadable `"author"` -> `unwitnessed`
    /// - absent `"author"` with non-empty `"session"` -> `model/marker`
    /// - absent both -> `unwitnessed`
    pub fn read_json(record: &Value) -> Self {
        if let Some(raw) = record.get("author") {
            return Self::from_json(raw).unwrap_or_else(|_| Self::unwitnessed());
        }
        if let Some(session) = record
            .get("session")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            return Self::marker(session.to_owned());
        }
        Self::unwitnessed()
    }

    /// Single-line YAML/JSON-safe encoding for front matter and sidecar strings.
    pub fn format_line(&self) -> String {
        match (&self.witness, &self.session) {
            (Witness::None, _) => "unwitnessed".to_owned(),
            (Witness::Answer, _) => "operator/answer".to_owned(),
            (Witness::Typed, _) => "operator/typed".to_owned(),
            (Witness::Marker, Some(s)) => format!("model/marker/{s}"),
            (Witness::Marker, None) => "model/marker".to_owned(),
            (Witness::Harness, Some(s)) => format!("model/harness/{s}"),
            (Witness::Harness, None) => "model/harness".to_owned(),
        }
    }

    /// Parse a front-matter or sidecar author line; defaults to `unwitnessed`.
    pub fn parse_line(raw: Option<&str>) -> Self {
        let Some(text) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
            return Self::unwitnessed();
        };
        if text.starts_with('{') {
            return serde_json::from_str::<Value>(text)
                .ok()
                .and_then(|v| Self::from_json(&v).ok())
                .unwrap_or_else(Self::unwitnessed);
        }
        if text == "unwitnessed" || text == "unwitnessed/none" {
            return Self::unwitnessed();
        }
        if text == "operator/answer" {
            return Self::answer();
        }
        if text == "operator/typed" {
            return Self::typed();
        }
        if let Some(rest) = text.strip_prefix("model/marker") {
            let session = rest
                .strip_prefix('/')
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            return Self {
                witness: Witness::Marker,
                session,
                agent: None,
                model: None,
            };
        }
        if let Some(rest) = text.strip_prefix("model/harness") {
            let session = rest
                .strip_prefix('/')
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            return Self {
                witness: Witness::Harness,
                session,
                agent: None,
                model: None,
            };
        }
        Self::unwitnessed()
    }

    /// Read a front-matter field (e.g. `accepted_author: ...`) from markdown text.
    pub fn read_frontmatter_field(markdown: &str, field: &str) -> Self {
        let prefix = format!("{field}:");
        let mut in_fm = false;
        for (i, line) in markdown.lines().enumerate() {
            let trimmed = line.trim();
            if i == 0 && trimmed == "---" {
                in_fm = true;
                continue;
            }
            if in_fm {
                if trimmed == "---" {
                    break;
                }
                if let Some(rest) = trimmed.strip_prefix(&prefix) {
                    let val = rest.trim().trim_matches('"').trim_matches('\'');
                    return Self::parse_line(Some(val));
                }
            }
        }
        Self::unwitnessed()
    }

    /// Human phrase for `kb policy` `would-owe` rows.
    pub fn describe(&self) -> &'static str {
        match self.witness {
            Witness::Harness => "a model filed",
            Witness::Marker => "filed in a session",
            Witness::None => "nobody vouches for",
            Witness::Answer | Witness::Typed => "the operator filed",
        }
    }
}

/// The core kernel's default [`Policy`] across all five classes.
pub fn default_policy() -> Policy {
    Policy {
        meets: author::default_takes(Class::Meets),
        sets_aside: author::default_takes(Class::SetsAside),
        reopens: author::default_takes(Class::Reopens),
        decides: author::default_takes(Class::Decides),
        settles: author::default_takes(Class::Settles),
    }
}

/// The one policy config line that keeps a `would-owe` record counting as-is.
pub fn keep_line(key: &str, stamp: &Stamp) -> String {
    match stamp.author() {
        Author::Model => format!("{key} = [\"operator\", \"model\"]"),
        Author::Unwitnessed => format!("{key} = [\"operator\", \"unwitnessed\"]"),
        Author::Operator => format!("{key} = [\"operator\"]"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_valid_pairs_round_trip_and_invalid_pairs_refuse() {
        let valid = [
            Stamp::harness(Some("s1".into()), Some("main".into()), Some("m1".into())),
            Stamp::marker("s2".into()),
            Stamp::answer(),
            Stamp::typed(),
            Stamp::unwitnessed(),
        ];
        for stamp in valid {
            let val = stamp.to_json();
            assert_eq!(Stamp::from_json(&val), Ok(stamp.clone()));
            assert_eq!(
                Stamp::parse_line(Some(&stamp.format_line())).witness,
                stamp.witness
            );
        }
        let invalid = [
            ("operator", "none"),
            ("operator", "marker"),
            ("operator", "harness"),
            ("model", "none"),
            ("model", "answer"),
            ("model", "typed"),
            ("unwitnessed", "marker"),
            ("unwitnessed", "harness"),
            ("unwitnessed", "answer"),
            ("unwitnessed", "typed"),
            ("other", "none"),
        ];
        for (kind, witness) in invalid {
            let val = json!({"kind": kind, "witness": witness});
            assert!(Stamp::from_json(&val).is_err(), "{kind}/{witness}");
            // Invalid author in a record reads back as unwitnessed.
            let rec = json!({"author": val, "session": "s9"});
            assert_eq!(Stamp::read_json(&rec), Stamp::unwitnessed());
        }
    }

    #[test]
    fn legacy_record_uses_session_marker_or_unwitnessed() {
        let with_session = json!({"by": "operator", "session": "abc12345"});
        let s = Stamp::read_json(&with_session);
        assert_eq!(s.witness, Witness::Marker);
        assert_eq!(s.author(), Author::Model);
        assert_eq!(s.session.as_deref(), Some("abc12345"));

        let without_session = json!({"by": "operator"});
        let u = Stamp::read_json(&without_session);
        assert_eq!(u.witness, Witness::None);
        assert_eq!(u.author(), Author::Unwitnessed);
    }
}
