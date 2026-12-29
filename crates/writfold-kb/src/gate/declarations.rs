//! Vocabulary declaration pins recorded on query-gate receipts (#1667).
//!
//! When a gate command runs `writfold kb find --where ...`, the query writes
//! the sorted list of vocabulary files it depended on and their combined
//! digest into `$WRITFOLD_GATE_DECLS` (inside the run's temporary artifacts
//! directory). `gate run` records that pin on the receipt (`"declarations"`);
//! gates that read no declarations omit the field so their receipts remain
//! byte-for-byte unchanged.
//!
//! Readers re-resolve the same directories against the present KB and judge
//! the pin through `writfold_core::gate::premise::pin` (`Calculus.premised`).
use crate::vocab::load::Vocabulary;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use writfold_core::pin::Pin;

/// Filename inside the per-run artifacts temp dir used for handoff.
pub const FILE_NAME: &str = ".writfold-decls.json";

/// One vocabulary declaration file recorded in a receipt.
#[tauten::persisted]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeclFile {
    pub path: String,
    pub digest: String,
}

/// The vocabulary declarations a query gate rested on.
#[tauten::persisted]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordedDecls {
    /// Directories checked: subset of `["kinds", "relations", "lifecycles"]`.
    pub dirs: Vec<String>,
    /// Combined `sha256:<hex>` digest over `dirs` and sorted `files`.
    pub digest: String,
    /// Sorted list of `(path, digest)` loaded when the query ran.
    pub files: Vec<DeclFile>,
}

/// Result of re-judging a receipt's recorded declarations against the present KB.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct JudgedDecls {
    pub pin: Pin,
    pub changed: Vec<String>,
    pub unread: Vec<String>,
}

impl JudgedDecls {
    /// Human-readable reason when the declaration pin does not hold.
    pub fn why(&self) -> Option<String> {
        match self.pin {
            Pin::Held => None,
            Pin::Unreadable | Pin::Aged => {
                let files = if self.unread.is_empty() {
                    "vocabulary".to_owned()
                } else {
                    self.unread
                        .iter()
                        .map(|p| short_vocab_path(p))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                Some(format!("vocabulary unreadable: {files}"))
            }
            Pin::Moved => {
                let files = if self.changed.is_empty() {
                    "declarations".to_owned()
                } else {
                    self.changed.join(", ")
                };
                Some(format!("vocabulary changed: {files}"))
            }
        }
    }
}

/// Read and remove the handoff file written by `find --where`, if present.
pub fn read_handoff(artifacts: &Path) -> Option<RecordedDecls> {
    let path = artifacts.join(FILE_NAME);
    let text = crate::files::text(&path).ok()?;
    #[expect(
        clippy::let_underscore_must_use,
        reason = "best-effort cleanup of temp handoff file"
    )]
    let _ = std::fs::remove_file(&path);
    let value: Value = serde_json::from_str(&text).ok()?;
    parse_obj(&value).ok()
}

/// Serialize `RecordedDecls` for receipt JSON.
pub fn to_json(d: &RecordedDecls) -> Value {
    let files: Vec<Value> = d
        .files
        .iter()
        .map(|f| json!({"path": f.path, "digest": f.digest}))
        .collect();
    json!({
        "dirs": d.dirs,
        "digest": d.digest,
        "files": files,
    })
}

/// Parse optional `"declarations"` from a receipt JSON object.
pub fn parse(root: &Value) -> Result<Option<RecordedDecls>, String> {
    let Some(val) = root.get("declarations") else {
        return Ok(None);
    };
    if val.is_null() {
        return Ok(None);
    }
    parse_obj(val).map(Some)
}

fn parse_obj(val: &Value) -> Result<RecordedDecls, String> {
    let dirs = val
        .get("dirs")
        .and_then(Value::as_array)
        .ok_or_else(|| "declarations.dirs must be an array".to_owned())?
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .ok_or_else(|| "declarations.dirs entry must be a string".to_owned())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let digest = val
        .get("digest")
        .and_then(Value::as_str)
        .ok_or_else(|| "declarations.digest must be a string".to_owned())?
        .to_owned();
    let files = val
        .get("files")
        .and_then(Value::as_array)
        .ok_or_else(|| "declarations.files must be an array".to_owned())?
        .iter()
        .map(|item| {
            let path = item
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| "declarations.files[].path must be a string".to_owned())?
                .to_owned();
            let digest = item
                .get("digest")
                .and_then(Value::as_str)
                .ok_or_else(|| "declarations.files[].digest must be a string".to_owned())?
                .to_owned();
            Ok(DeclFile { path, digest })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(RecordedDecls {
        dirs,
        digest,
        files,
    })
}

/// Judge a receipt's recorded declarations against the present KB vocabulary.
pub fn judge(recorded: Option<&RecordedDecls>, vocab: Option<&Vocabulary>) -> Option<JudgedDecls> {
    let rec = recorded?;
    let kinds = rec.dirs.iter().any(|d| d == "kinds");
    let relations = rec.dirs.iter().any(|d| d == "relations");
    let lifecycles = rec.dirs.iter().any(|d| d == "lifecycles");
    let now = crate::vocab::load::declarations_snapshot(vocab, kinds, relations, lifecycles);
    if !now.whole {
        let pin = writfold_core::gate::premise::pin(rec.digest.as_bytes(), false, &[]);
        return Some(JudgedDecls {
            pin,
            changed: Vec::new(),
            unread: now.unread,
        });
    }
    let pin = writfold_core::gate::premise::pin(rec.digest.as_bytes(), true, now.digest.as_bytes());
    let changed = if pin == Pin::Moved {
        diff_files(&rec.files, &now.files)
    } else {
        Vec::new()
    };
    Some(JudgedDecls {
        pin,
        changed,
        unread: Vec::new(),
    })
}

fn diff_files(old: &[DeclFile], new: &[(String, String)]) -> Vec<String> {
    let old_map: BTreeMap<&str, &str> = old
        .iter()
        .map(|f| (f.path.as_str(), f.digest.as_str()))
        .collect();
    let new_map: BTreeMap<&str, &str> = new.iter().map(|(p, d)| (p.as_str(), d.as_str())).collect();
    let mut changed = Vec::new();
    for (p, d) in &new_map {
        if old_map.get(p) != Some(d) {
            changed.push(short_vocab_path(p).to_owned());
        }
    }
    for p in old_map.keys() {
        if !new_map.contains_key(p) {
            changed.push(short_vocab_path(p).to_owned());
        }
    }
    changed.sort();
    changed.dedup();
    changed
}

fn short_vocab_path(path: &str) -> &str {
    path.strip_prefix(".writfold/vocabulary/").unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_json_and_absent_field() {
        let none = parse(&json!({"schema": "writfold-gate-receipt/1"}));
        assert_eq!(none, Ok(None));

        let rec = RecordedDecls {
            dirs: vec!["kinds".into(), "relations".into()],
            digest: "sha256:abcd".into(),
            files: vec![DeclFile {
                path: ".writfold/vocabulary/relations/owned-by.toml".into(),
                digest: "sha256:1234".into(),
            }],
        };
        let wrapped = json!({"declarations": to_json(&rec)});
        assert_eq!(parse(&wrapped), Ok(Some(rec)));
    }

    #[test]
    fn diff_names_added_removed_and_changed_files() {
        let old = vec![
            DeclFile {
                path: ".writfold/vocabulary/kinds/service.toml".into(),
                digest: "sha256:11".into(),
            },
            DeclFile {
                path: ".writfold/vocabulary/relations/old.toml".into(),
                digest: "sha256:22".into(),
            },
        ];
        let new = vec![
            (
                ".writfold/vocabulary/kinds/service.toml".into(),
                "sha256:11".into(),
            ),
            (
                ".writfold/vocabulary/relations/owned-by.toml".into(),
                "sha256:33".into(),
            ),
        ];
        assert_eq!(
            diff_files(&old, &new),
            vec!["relations/old.toml", "relations/owned-by.toml"]
        );
    }

    #[test]
    fn why_formats_moved_and_unreadable() {
        let held = JudgedDecls {
            pin: Pin::Held,
            changed: Vec::new(),
            unread: Vec::new(),
        };
        assert_eq!(held.why(), None);
        let moved = JudgedDecls {
            pin: Pin::Moved,
            changed: vec!["relations/owned-by.toml".into()],
            unread: Vec::new(),
        };
        assert_eq!(
            moved.why().as_deref(),
            Some("vocabulary changed: relations/owned-by.toml")
        );
        let unread = JudgedDecls {
            pin: Pin::Unreadable,
            changed: Vec::new(),
            unread: vec![".writfold/vocabulary/relations/owned-by.toml".into()],
        };
        assert_eq!(
            unread.why().as_deref(),
            Some("vocabulary unreadable: relations/owned-by.toml")
        );
    }
}
