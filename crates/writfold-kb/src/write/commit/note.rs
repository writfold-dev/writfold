//! The note of one plan, under the Git directory: what a verb is about to
//! publish, and what stands where it was not committed. It is written before
//! the first file and removed after the branch moved.
use crate::workspace::{Repo, Workspace};
use crate::write::Op;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// One file of the plan.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Noted {
    pub path: String,
    /// The SHA-256 of the bytes the verb publishes.
    pub bytes: String,
    /// For a file the verb replaces: the blob IDs the old bytes have, as
    /// they are and with their CRLF read as LF, in either of Git's hashes.
    /// `None` for a new file.
    pub base: Option<Vec<String>>,
}

impl Noted {
    /// Whether the file in the work tree holds the noted bytes.
    pub fn published(&self, root: &Path) -> bool {
        crate::files::whole(root.join(&self.path))
            .is_ok_and(|now| crate::write::atomic::digest(&now) == self.bytes)
    }

    /// Whether the verb never wrote the file: it is still not there, or
    /// still holds what stood before.
    pub fn untouched(&self, root: &Path) -> bool {
        match (crate::files::whole(root.join(&self.path)), &self.base) {
            (Err(error), None) => error.kind() == std::io::ErrorKind::NotFound,
            (Ok(now), Some(before)) => base(&now).first() == before.first(),
            _ => false,
        }
    }
}

/// How a plan is being committed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    /// By the verb whose plan it is.
    Own,
    /// By a later verb that found its note.
    Recovered,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Note {
    /// The note's name, and that of its pending ref.
    pub id: String,
    pub verb: String,
    /// The record or run the commit's subject names.
    pub subject: String,
    pub run: Option<String>,
    pub session: Option<String>,
    /// The branch `HEAD` named when the plan was made; `None` when it was
    /// detached.
    pub branch: Option<String>,
    /// In the order the verb publishes them.
    pub paths: Vec<Noted>,
    /// Why Writfold will not commit it, once found.
    pub left: Option<String>,
}

/// The branch the work tree's `HEAD` file names, read without a Git.
pub fn branch(repo: &Repo) -> Option<String> {
    let head = crate::files::text(repo.git_dir.join("HEAD")).ok()?;
    let named = head.strip_prefix("ref: ")?.trim_end();
    Some(
        named
            .strip_prefix("refs/heads/")
            .unwrap_or(named)
            .to_owned(),
    )
}

/// The object ID Git gives a blob of these bytes, for a repository whose IDs
/// are `len` hex digits long.
fn blob_id(bytes: &[u8], len: usize) -> String {
    let header = format!("blob {}\0", bytes.len());
    if len == 64 {
        let mut hash = Sha256::new();
        hash.update(header.as_bytes());
        hash.update(bytes);
        return crate::hex::hex(&hash.finalize());
    }
    let mut hash = sha1::Sha1::new();
    hash.update(header.as_bytes());
    hash.update(bytes);
    crate::hex::hex(&hash.finalize())
}

fn base(bytes: &[u8]) -> Vec<String> {
    let mut lf = Vec::with_capacity(bytes.len());
    let mut rest = bytes.iter().peekable();
    while let Some(&byte) = rest.next() {
        if byte != b'\r' || rest.peek() != Some(&&b'\n') {
            lf.push(byte);
        }
    }
    [40, 64]
        .into_iter()
        .flat_map(|len| [blob_id(bytes, len), blob_id(&lf, len)])
        .collect()
}

fn files(root: &Path, op: &Op) -> Vec<Noted> {
    let new = |path: String, bytes: &[u8]| Noted {
        path,
        bytes: crate::write::atomic::digest(bytes),
        base: None,
    };
    match op {
        Op::Create { path, bytes } => vec![new(path.clone(), bytes)],
        Op::Replace { path, bytes, .. } => vec![Noted {
            base: crate::files::whole(root.join(path))
                .ok()
                .map(|old| base(&old)),
            ..new(path.clone(), bytes)
        }],
        Op::CreateDir { path, files } => (files.iter())
            .filter(|(name, _)| !name.ends_with('/'))
            .map(|(name, bytes)| new(format!("{path}/{name}"), bytes))
            .collect(),
        Op::Check(_) | Op::AbsentPrefix { .. } => Vec::new(),
    }
}

/// The run of `path`, and what a commit calls it.
fn named(path: &str) -> (Option<String>, String) {
    let mut parts = path.split('/');
    let run = match (parts.next(), parts.next()) {
        (Some("runs"), Some(id)) => Some(id.to_owned()),
        _ => None,
    };
    let subject = run.clone().unwrap_or_else(|| {
        let file = path.rsplit('/').next().unwrap_or(path);
        file.rsplit_once('.')
            .map_or(file, |(stem, _)| stem)
            .to_owned()
    });
    (run, subject)
}

pub fn folder(state: &Path) -> PathBuf {
    state.join("uncommitted")
}

impl Note {
    pub fn planned(ws: &Workspace, repo: &Repo, verb: &str, ops: &[Op]) -> Self {
        let paths: Vec<Noted> = ops.iter().flat_map(|op| files(&ws.root, op)).collect();
        let (run, subject) = paths
            .first()
            .map_or_else(Default::default, |one| named(&one.path));
        Self {
            id: crate::write::unique(crate::time::now(), verb),
            verb: verb.to_owned(),
            subject,
            run,
            session: ws.seat.session.clone(),
            branch: branch(repo),
            paths,
            left: None,
        }
    }

    fn file(&self, state: &Path) -> PathBuf {
        folder(state).join(format!("{}.json", self.id))
    }

    fn value(&self) -> Value {
        let paths: Vec<Value> = (self.paths.iter())
            .map(|one| json!({"path": one.path, "bytes": one.bytes, "base": one.base}))
            .collect();
        json!({
            "verb": self.verb, "subject": self.subject, "run": self.run,
            "session": self.session, "branch": self.branch, "paths": paths, "left": self.left,
        })
    }

    pub fn save(&self, state: &Path) -> std::io::Result<()> {
        let folder = folder(state);
        std::fs::create_dir_all(&folder)?;
        let temporary = folder.join(format!(".{}.tmp", self.id));
        let mut file = std::fs::File::create(&temporary)?;
        file.write_all(self.value().to_string().as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&temporary, self.file(state))?;
        crate::write::atomic::sync_dir(&folder).map_err(std::io::Error::other)
    }

    pub fn remove(&self, state: &Path) {
        // One that stays is found again, and dropped once HEAD holds it.
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a note that stays is found again and dropped"
        )]
        let _ = std::fs::remove_file(self.file(state));
    }

    fn read(id: &str, text: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(text).ok()?;
        let word = |key: &str| value.get(key)?.as_str().map(str::to_owned);
        let paths = (value.get("paths")?.as_array()?.iter())
            .map(|one| {
                let base = one.get("base").and_then(Value::as_array).map(|ids| {
                    ids.iter()
                        .filter_map(|id| id.as_str().map(str::to_owned))
                        .collect()
                });
                Some(Noted {
                    path: one.get("path")?.as_str()?.to_owned(),
                    bytes: one.get("bytes")?.as_str()?.to_owned(),
                    base,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            id: id.to_owned(),
            verb: word("verb")?,
            subject: word("subject")?,
            run: word("run"),
            session: word("session"),
            branch: word("branch"),
            paths,
            left: word("left"),
        })
    }

    /// Every note of this work tree, oldest first.
    pub fn all(state: &Path) -> Vec<Self> {
        let Ok(entries) = std::fs::read_dir(folder(state)) else {
            return Vec::new();
        };
        let mut notes: Vec<Self> = entries
            .filter_map(std::result::Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name().into_string().ok()?;
                let id = name.strip_suffix(".json")?;
                Self::read(id, &crate::files::text(entry.path()).ok()?)
            })
            .collect();
        notes.sort_by(|a, b| a.id.cmp(&b.id));
        notes
    }
}
