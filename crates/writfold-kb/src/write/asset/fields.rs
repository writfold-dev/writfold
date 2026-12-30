//! Extra asset keys (#419): argv scalars, the selected kinds and their
//! diagnostics are tested inputs to the proved `field_problem` guard.
use super::Json;
use crate::defs::Sink;
use crate::error::{KbError, Result};
use crate::vocab::names::Found;
use crate::vocab::{FieldType, Kind, Parsed, Vocabulary, admit, decl_field, sema};
use std::collections::BTreeMap;
use writfold_core::ontology::asset_fields::{Problem, field_problem};
use writfold_sources::diag::{self, Diagnostic};

/// One `KEY:TYPE=VALUE` occurrence. Construction by parsing keeps even
/// direct requests to single-line scalars, without inferring their types.
#[derive(Clone, Debug)]
pub struct AssetField {
    key: String,
    value: Json,
}

impl std::str::FromStr for AssetField {
    type Err = String;

    fn from_str(raw: &str) -> std::result::Result<Self, String> {
        let syntax = "--field needs KEY:TYPE=VALUE on one line (integer, boolean or string)";
        let (head, text) = raw.split_once('=').ok_or(syntax)?;
        let (key, tag) = head.split_once(':').ok_or(syntax)?;
        if !decl_field::is_key(key) || text.contains(['\r', '\n']) {
            return Err(syntax.into());
        }
        let value = match FieldType::of(tag).ok_or(syntax)? {
            FieldType::Integer => {
                // The signed decimal spelling of the parsed i64 is canonical
                // (in particular, no plus sign, leading zeros or negative zero).
                let n = text.parse::<i64>().ok().filter(|n| n.to_string() == text);
                Json::Int(n.ok_or_else(|| format!("--field {key} needs a decimal i64"))?)
            }
            FieldType::Boolean => match text {
                "true" => Json::Bool(true),
                "false" => Json::Bool(false),
                _ => return Err(format!("--field {key} needs true or false")),
            },
            FieldType::String => Json::Text(text.to_owned()),
            // A `ref` field takes a string; no list is given in argv (#940).
            FieldType::List | FieldType::Ref => return Err(syntax.into()),
        };
        Ok(Self {
            key: key.to_owned(),
            value,
        })
    }
}

const PROTECTED: &[&str] = &[
    "id",
    "kind",
    "name",
    "aliases",
    "owner",
    "lifecycle",
    "projects",
    "schema_version",
    "locator",
    "notes",
    "owner_source",
    "inspect",
    "created",
    "verified_at",
    "ttl",
    "writfold_catalog",
    "writfold_change",
];

struct Chain<'a> {
    kind: &'a str,
    vocab: Option<&'a Vocabulary>,
    found: Found,
    rooted: bool,
    files: Vec<&'a Parsed<Kind>>,
}

impl<'a> Chain<'a> {
    fn of(vocab: Option<&'a Vocabulary>, kind: &'a str) -> Self {
        let found = vocab.map_or(Found::Missing, |v| v.kinds.find("", kind));
        let (files, rooted) = match (vocab, &found) {
            (Some(v), Found::One(at)) => {
                let (indices, rooted) = v.chain(*at);
                let files: Option<Vec<_>> = indices.iter().map(|i| v.kinds.files.get(*i)).collect();
                match files {
                    Some(files) => (files, rooted),
                    None => (Vec::new(), false),
                }
            }
            _ => (Vec::new(), false),
        };
        Self {
            kind,
            vocab,
            found,
            rooted,
            files,
        }
    }

    /// `of_vocabulary` checks every parsed file, but `Report.sources`
    /// includes only files with diagnostics. Check coverage on the input,
    /// then filter the completed, uncapped pass by its exact source paths.
    fn errors(&self) -> Option<Vec<Diagnostic>> {
        let v = self.vocab?;
        if !self.rooted || self.files.is_empty() || v.kinds.unlisted.is_some() {
            return None;
        }
        for file in &self.files {
            if file.value.as_ref().ok()?.at.path != file.shown {
                return None;
            }
        }
        let report = sema::of_vocabulary(v);
        let selected = report
            .diagnostics
            .into_iter()
            .filter(|d| d.is_error() && self.files.iter().any(|file| file.shown == d.file));
        Some(selected.collect())
    }

    fn guard(&self, fields: &[AssetField], errors: Option<&[Diagnostic]>) -> Result<()> {
        let listed = self.vocab.is_some_and(|v| v.kinds.unlisted.is_none());
        let matches = match &self.found {
            Found::One(_) => 1,
            Found::Many(indices) => indices.len(),
            Found::Missing | Found::Unlisted => 0,
        };
        // A single exact-name table across all three lists. Only names are
        // interned: keep every occurrence, even on the same inherited key.
        let mut keys = BTreeMap::new();
        let mut id = |key| {
            let next = keys.len();
            *keys.entry(key).or_insert(next)
        };
        let supplied: Vec<_> = fields.iter().map(|f| id(f.key.as_str())).collect();
        let protected: Vec<_> = PROTECTED.iter().map(|&key| id(key)).collect();
        let declared: Vec<_> = self
            .files
            .iter()
            .filter_map(|f| f.value.as_ref().ok())
            .flat_map(|k| &k.fields)
            .map(|f| id(f.key.value.as_str()))
            .collect();
        let problem = field_problem(
            listed,
            matches,
            self.rooted,
            errors.map(<[_]>::len),
            &supplied,
            &protected,
            &declared,
        );
        let Some(problem) = problem else {
            return Ok(());
        };
        let why = match problem {
            Problem::Unresolved => self.unresolved(),
            Problem::Unchecked => {
                let paths: Vec<_> = self.files.iter().map(|f| f.shown.as_str()).collect();
                format!("kind diagnostics unavailable ({})", paths.join(", "))
            }
            Problem::Invalid => errors
                .and_then(|e| e.first())
                .map(diag::line)
                .unwrap_or_else(|| "invalid declaration".to_owned()),
            Problem::Protected(i) => self.key_error(fields.get(i), "protected"),
            Problem::Duplicate(i) => self.key_error(fields.get(i), "duplicate"),
            Problem::Undeclared(i) => self.key_error(fields.get(i), "undeclared"),
        };
        Err(KbError::Refused(format!(
            "--field for kind {}: {why}",
            self.kind
        )))
    }

    fn key_error(&self, field: Option<&AssetField>, why: &str) -> String {
        let key = field.map_or("?", |f| f.key.as_str());
        let source = self
            .files
            .iter()
            .find_map(|file| {
                let decl = file
                    .value
                    .as_ref()
                    .ok()?
                    .fields
                    .iter()
                    .find(|f| f.key.value == key)?;
                let at = Sink::new(&file.shown, &file.text).at(decl.header);
                Some(format!("{}:{}", file.shown, at.line))
            })
            .or_else(|| Some(admit::shown(&self.files.first()?.value.as_ref().ok()?.at)));
        let at = source.map(|s| format!(" ({s})")).unwrap_or_default();
        format!("{why} key {key}{at}")
    }

    fn unresolved(&self) -> String {
        let Some(v) = self.vocab else {
            return "no vocabulary".into();
        };
        if let Some(problem) = &v.kinds.unlisted {
            return problem.why();
        }
        if let Found::Many(indices) = &self.found {
            let paths: Vec<_> = indices
                .iter()
                .filter_map(|i| v.kinds.files.get(*i))
                .map(|f| match &f.value {
                    Ok(k) => admit::shown(&k.at),
                    Err(_) => f.shown.clone(),
                })
                .collect();
            return format!("ambiguous declaration ({})", paths.join(", "));
        }
        let Some(last) = self.files.last() else {
            return "kind not declared".into();
        };
        let kind = match &last.value {
            Ok(kind) => kind,
            Err(problem) => return problem.why(),
        };
        if let Some(parent) = kind.is_a.first() {
            let at = Sink::new(&last.shown, &last.text).at(parent.span);
            return format!(
                "is_a {} does not lead to a root ({}:{})",
                parent.value, last.shown, at.line
            );
        }
        format!("unresolved declaration ({})", admit::shown(&kind.at))
    }
}

pub(super) fn checked<'a>(
    vocab: Option<&Vocabulary>,
    kind: &str,
    fields: &'a [AssetField],
) -> Result<Vec<(&'a str, Json)>> {
    let chain = Chain::of(vocab, kind);
    chain.guard(fields, chain.errors().as_deref())?;
    let mut extras: Vec<_> = fields
        .iter()
        .map(|f| (f.key.as_str(), f.value.clone()))
        .collect();
    extras.sort_unstable_by_key(|(key, _)| *key);
    Ok(extras)
}

#[cfg(test)]
mod tests;
