//! Set-aside statements (#240, RFC 2026-11-29-set-aside-on-the-record):
//! a person's word, on the record, that a filing of the run which does
//! not read (`[invalid]`) is declared out of the run's account, with a
//! reason. `runs/<run>/statements/set-aside-<time>-<hex>.json`, schema
//! `writfold-statement/1`, `kind: "set-aside"`, written create-new.
//!
//! It is about bytes: it names the file and the SHA-256 of its bytes when
//! it was set aside, and moves the file only while both still hold and
//! the file still does not read. How each filing is accounted is the
//! proved `writfold_core::account::member` (law U: a filing that reads is
//! judged whatever anyone stated; one that does not read is left over
//! unless a statement about its present bytes declares it out), counted
//! through `account::remainder`. Reading and matching are tested.
use super::receipt::canonical;
use super::statement::{DIR, SCHEMA};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;
use writfold_core::account::{self, Member};

/// The file-name prefix of a set-aside statement.
pub const PREFIX: &str = "set-aside-";
pub const KIND: &str = "set-aside";

/// One set-aside statement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SetAside {
    pub run: String,
    /// The filing set aside, KB-relative.
    pub file: String,
    /// `sha256:<hex>` of its bytes when it was set aside.
    pub file_digest: String,
    /// Why it read invalid then.
    pub was: String,
    pub reason: String,
    pub by: String,
    pub recorded: String,
    pub seq: u64,
    pub author: Option<crate::author::Stamp>,
}

/// One set-aside file of a run.
#[derive(Clone, Debug)]
pub struct Filed {
    pub path: String,
    pub parsed: Result<SetAside, String>,
}

fn sha(bytes: &[u8]) -> String {
    format!("sha256:{}", crate::hex::hex(&Sha256::digest(bytes)))
}

/// `sha256:<hex>` of a KB file's bytes, `None` when it cannot be read.
pub fn digest_of(root: &Path, path: &str) -> Option<String> {
    crate::files::whole(root.join(path)).ok().map(|b| sha(&b))
}

/// The statement's bytes: two-space JSON with a digest over the rest.
pub fn bytes(s: &SetAside) -> Vec<u8> {
    let mut value = json!({
        "schema": SCHEMA, "kind": KIND, "run": s.run, "file": s.file,
        "file_digest": s.file_digest, "was": s.was, "reason": s.reason,
        "by": s.by, "recorded": s.recorded, "seq": s.seq,
    });
    if let (Some(author), Value::Object(map)) = (&s.author, &mut value) {
        map.insert("author".into(), author.to_json());
    }
    let digest = sha(canonical(&value).as_bytes());
    if let Value::Object(map) = &mut value {
        map.insert("digest".into(), Value::String(digest));
    }
    let mut out = serde_json::to_vec_pretty(&value).unwrap_or_default();
    out.push(b'\n');
    out
}

/// Read one set-aside statement of `run`.
pub fn parse(text: &str, run: &str) -> Result<SetAside, String> {
    let mut value: Value = serde_json::from_str(text).map_err(|e| format!("not JSON ({e})"))?;
    let claimed = (value.as_object_mut())
        .ok_or("not a JSON object")?
        .remove("digest");
    let s = |key: &str| -> Result<String, String> {
        (value.get(key).and_then(Value::as_str))
            .filter(|t| !t.is_empty() && !t.contains(['\n', '\r']))
            .map(str::to_owned)
            .ok_or_else(|| format!("{key} is missing or not a one-line string"))
    };
    if s("schema")? != SCHEMA || s("kind")? != KIND {
        return Err(format!("not a {KIND} statement"));
    }
    if claimed.as_ref().and_then(Value::as_str) != Some(sha(canonical(&value).as_bytes()).as_str())
    {
        return Err("its digest does not match its content".into());
    }
    if s("run")? != run {
        return Err("its run does not match where it is filed".into());
    }
    Ok(SetAside {
        run: s("run")?,
        file: s("file")?,
        file_digest: s("file_digest")?,
        was: s("was")?,
        reason: s("reason")?,
        by: s("by")?,
        recorded: s("recorded")?,
        seq: value
            .get("seq")
            .and_then(Value::as_u64)
            .ok_or("seq is not a count")?,
        author: value
            .get("author")
            .map(|_| crate::author::Stamp::read_json(&value)),
    })
}

/// Every set-aside statement of the run in `run_dir`, by name.
pub fn filed(root: &Path, run_dir: &str, run: &str) -> Vec<Filed> {
    let dir = root.join(run_dir).join(DIR);
    let mut names: Vec<String> = (std::fs::read_dir(&dir).into_iter().flatten().flatten())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(PREFIX) && n.ends_with(".json"))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let path = format!("{run_dir}/{DIR}/{name}");
            let parsed = crate::files::whole_text(root.join(&path))
                .map_err(|e| format!("unreadable ({e})"))
                .and_then(|t| parse(&t, run));
            Filed { path, parsed }
        })
        .collect()
}

/// The set-aside that moves `path` now, when one does: a statement that
/// reads, names it, and holds the digest of its present bytes.
pub fn standing<'a>(root: &Path, all: &'a [Filed], path: &str) -> Option<&'a SetAside> {
    let now = digest_of(root, path);
    (all.iter().rev())
        .filter_map(|f| f.parsed.as_ref().ok())
        .find(|s| s.file == path && now.as_deref() == Some(s.file_digest.as_str()))
}

/// How a filing that does not read is accounted: declared out by a
/// set-aside about its present bytes, else left over (`account::member`
/// with `read = false`).
pub fn member(root: &Path, all: &[Filed], path: &str) -> Member {
    let named = all
        .iter()
        .filter_map(|f| f.parsed.as_ref().ok())
        .any(|s| s.file == path);
    let present = standing(root, all, path).is_some();
    account::member(false, named, present)
}

/// The members of an account: each filing that does not read, then each
/// set-aside statement that does not read (never stated about).
pub fn members(root: &Path, all: &[Filed], invalid: &[&str]) -> Vec<Member> {
    let mut out: Vec<Member> = invalid.iter().map(|p| member(root, all, p)).collect();
    for _ in all.iter().filter(|f| f.parsed.is_err()) {
        out.push(account::member(false, false, false));
    }
    out
}

/// `(left over, declared out)` counts of `members`.
pub fn counts(ms: &[Member]) -> (usize, usize) {
    let left = account::remainder(ms);
    let out = ms.iter().filter(|m| **m == Member::DeclaredOut).count();
    (left, out)
}

impl super::status::Filings {
    /// The filings that do not read, KB-relative.
    pub fn unread_paths(&self) -> Vec<&str> {
        let receipts = self
            .receipts
            .iter()
            .filter(|f| f.parsed.is_err())
            .map(|f| f.path.as_str());
        let statements =
            (self.statements.iter().filter(|f| f.parsed.is_err())).map(|f| f.path.as_str());
        let covers = self
            .covers
            .iter()
            .filter(|f| f.parsed.is_err())
            .map(|f| f.path.as_str());
        receipts.chain(statements).chain(covers).collect()
    }

    /// `(left over, set aside)`: each filing that does not read, and each
    /// set-aside statement that does not read, through the proved
    /// `account::member` (#240). A run with no set-aside statement counts
    /// every unread filing, as before (`no_statement_unchanged`).
    pub fn accounted(&self) -> (usize, usize) {
        let ms = members(&self.root, &self.set_asides, &self.unread_paths());
        counts(&ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> SetAside {
        SetAside {
            run: "run-1".into(),
            file: "runs/r/gates/unit-x.json".into(),
            file_digest: "sha256:00".into(),
            was: "seq is missing or not a count".into(),
            reason: "written before v0.6.0-dev.19".into(),
            by: "owner".into(),
            recorded: "2026-11-30T00:00:00Z".into(),
            seq: 1,
            author: None,
        }
    }

    #[test]
    fn round_trips_and_an_edit_is_invalid() -> Result<(), String> {
        let text = String::from_utf8(bytes(&sample())).map_err(|e| e.to_string())?;
        assert_eq!(parse(&text, "run-1")?, sample());
        assert!(parse(&text.replace("owner", "someone"), "run-1").is_err());
        assert!(parse(&text, "run-2").is_err());
        Ok(())
    }
}
