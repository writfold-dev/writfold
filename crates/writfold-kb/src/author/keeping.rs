//! Acceptances from before authorship was recorded (#1847, RFC `docs/rfcs/2026-12-26-who-said-it.md`).
//!
//! One create-only file at `.writfold/kept-acceptances.json` lists every
//! decision that read `status: accepted` at the moment the keeping was
//! created, by ID and by `sha256:<hex>` of its bytes. Once created it is never
//! replaced (`keeping_never_replaced`); a kept decision whose bytes later
//! change falls out (`changed_falls_out`).
use super::{Stamp, policy};
use crate::error::Result;
use crate::index::query::{self, Rec};
use crate::session::Session;
use crate::write::atomic::digest as bytes_digest;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;
use writfold_core::author::{Accepted, KeptEntry, Policy, accepts, is_kept};

/// Fixed path of the KB's keeping record, relative to the KB root.
pub const PATH: &str = ".writfold/kept-acceptances.json";
/// Schema name of the keeping record.
pub const SCHEMA: &str = "writfold-kept-acceptances/1";

/// One parsed entry of `.writfold/kept-acceptances.json`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub id: String,
    pub digest: String,
}

/// A parsed keeping file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Keeping {
    pub recorded: String,
    pub author: Stamp,
    pub entries: Vec<Entry>,
    pub digest: String,
}

/// How a decision's `status: accepted` stands under Law W.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Acceptance {
    /// Not `status: accepted`.
    Other,
    /// Accepted by an author the project's policy takes.
    Counted,
    /// Accepted before authorship was recorded and still matches the keeping.
    Kept,
    /// `status: accepted` in the file, but neither witnessed nor kept: reads
    /// as `proposed` for live answers, disputes, and steps out of `accepted`.
    Unwitnessed,
}

impl Keeping {
    /// Convert entries into the core kernel's [`KeptEntry`] slice.
    pub fn kernel_entries(&self) -> Vec<KeptEntry> {
        self.entries
            .iter()
            .map(|e| KeptEntry {
                id: e.id.as_bytes().to_vec(),
                digest: e.digest.as_bytes().to_vec(),
            })
            .collect()
    }

    /// Render the canonical JSON bytes of this keeping record.
    pub fn to_bytes(&self) -> Vec<u8> {
        let entries: Vec<Value> = self
            .entries
            .iter()
            .map(|e| json!({"id": e.id, "digest": e.digest}))
            .collect();
        let value = json!({
            "schema": SCHEMA,
            "recorded": self.recorded,
            "author": self.author.to_json(),
            "entries": entries,
            "digest": self.digest,
        });
        let mut out = serde_json::to_string_pretty(&value).unwrap_or_default();
        out.push('\n');
        out.into_bytes()
    }
}

fn canonical_digest(recorded: &str, author: &Stamp, entries: &[Entry]) -> String {
    let entries_val: Vec<Value> = entries
        .iter()
        .map(|e| json!({"id": e.id, "digest": e.digest}))
        .collect();
    let body = json!({
        "schema": SCHEMA,
        "recorded": recorded,
        "author": author.to_json(),
        "entries": entries_val,
    });
    let raw = serde_json::to_string(&body).unwrap_or_default();
    let hex = crate::hex::hex(&Sha256::digest(raw.as_bytes()));
    format!("sha256:{hex}")
}

/// Parse and verify `.writfold/kept-acceptances.json`.
pub fn parse(bytes: &[u8]) -> std::result::Result<Keeping, String> {
    let v: Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let obj = v
        .as_object()
        .ok_or_else(|| "keeping must be a JSON object".to_owned())?;
    if obj.get("schema").and_then(Value::as_str) != Some(SCHEMA) {
        return Err(format!("schema is not {SCHEMA:?}"));
    }
    let recorded = obj
        .get("recorded")
        .and_then(Value::as_str)
        .ok_or_else(|| "recorded missing".to_owned())?
        .to_owned();
    let author = obj
        .get("author")
        .map(Stamp::from_json)
        .transpose()?
        .unwrap_or_else(Stamp::unwitnessed);
    let raw_entries = obj
        .get("entries")
        .and_then(Value::as_array)
        .ok_or_else(|| "entries missing".to_owned())?;
    let mut entries = Vec::with_capacity(raw_entries.len());
    for item in raw_entries {
        let id = item
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| "entry.id missing".to_owned())?
            .to_owned();
        let digest = item
            .get("digest")
            .and_then(Value::as_str)
            .ok_or_else(|| "entry.digest missing".to_owned())?
            .to_owned();
        entries.push(Entry { id, digest });
    }
    let digest = obj
        .get("digest")
        .and_then(Value::as_str)
        .ok_or_else(|| "digest missing".to_owned())?
        .to_owned();
    let expected = canonical_digest(&recorded, &author, &entries);
    if digest != expected {
        return Err("keeping digest mismatch".to_owned());
    }
    Ok(Keeping {
        recorded,
        author,
        entries,
        digest,
    })
}

/// Read the KB's keeping file if present and valid.
pub fn read(kb_root: &Path) -> Option<Keeping> {
    let bytes = crate::files::bytes(kb_root.join(PATH)).ok()?;
    parse(&bytes).ok()
}

/// Build the keeping record from every decision currently reading
/// `status: accepted` in `session`.
pub fn build(session: &Session<'_>) -> Result<Keeping> {
    let decisions = query::records(
        &session.conn,
        "kind = 'decision' AND status = 'accepted' ORDER BY id",
        &[],
    )?;
    let mut entries = Vec::new();
    for rec in decisions {
        let bytes = crate::files::bytes(session.ws.root.join(&rec.path))?;
        entries.push(Entry {
            id: rec.id,
            digest: bytes_digest(&bytes),
        });
    }
    let recorded = crate::time::stamp(session.now);
    let author = Stamp::for_workspace(session.ws);
    let digest = canonical_digest(&recorded, &author, &entries);
    Ok(Keeping {
        recorded,
        author,
        entries,
        digest,
    })
}

/// Judge a decision record's acceptance using [`writfold_core::author::accepts`]
/// and [`writfold_core::author::is_kept`].
pub fn judge_bytes(
    policy: &Policy,
    kept: &[KeptEntry],
    id: &str,
    status: Option<&str>,
    bytes: &[u8],
) -> Acceptance {
    if status != Some("accepted") {
        return Acceptance::Other;
    }
    let text = std::str::from_utf8(bytes).unwrap_or_default();
    let stamp = Stamp::read_frontmatter_field(text, "accepted_author");
    let digest = bytes_digest(bytes);
    let decision = Accepted {
        id: id.as_bytes().to_vec(),
        digest: digest.as_bytes().to_vec(),
        accepted: true,
        witness: stamp.witness,
    };
    if !accepts(policy, kept, &decision) {
        return Acceptance::Unwitnessed;
    }
    if writfold_core::author::counts(policy, writfold_core::author::Act::Accept, stamp.witness) {
        Acceptance::Counted
    } else if is_kept(kept, &decision) {
        Acceptance::Kept
    } else {
        Acceptance::Unwitnessed
    }
}

/// Judge a decision record from disk against `kb_root`'s policy and keeping.
pub fn of_record(kb_root: &Path, rec: &Rec) -> Acceptance {
    if rec.kind != "decision" || rec.status.as_deref() != Some("accepted") {
        return Acceptance::Other;
    }
    let policy = policy::kb_policy(kb_root);
    let kept = read(kb_root)
        .map(|k| k.kernel_entries())
        .unwrap_or_default();
    let Ok(bytes) = crate::files::bytes(kb_root.join(&rec.path)) else {
        return Acceptance::Unwitnessed;
    };
    judge_bytes(&policy, &kept, &rec.id, rec.status.as_deref(), &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeping_round_trips_and_changed_bytes_fall_out() {
        let content = b"---\nid: decision/d1\nstatus: accepted\n---\nbody\n";
        let digest = bytes_digest(content);
        let author = Stamp::unwitnessed();
        let entries = vec![Entry {
            id: "decision/d1".into(),
            digest,
        }];
        let recorded = "2026-12-29T00:00:00Z".to_owned();
        let kd = canonical_digest(&recorded, &author, &entries);
        let keeping = Keeping {
            recorded,
            author,
            entries,
            digest: kd,
        };
        let parsed = parse(&keeping.to_bytes()).ok();
        assert_eq!(parsed.as_ref(), Some(&keeping));

        let policy = super::super::default_policy();
        let kept = keeping.kernel_entries();
        assert_eq!(
            judge_bytes(&policy, &kept, "decision/d1", Some("accepted"), content),
            Acceptance::Kept
        );
        let edited = b"---\nid: decision/d1\nstatus: accepted\n---\nedited\n";
        assert_eq!(
            judge_bytes(&policy, &kept, "decision/d1", Some("accepted"), edited),
            Acceptance::Unwitnessed
        );
    }
}
