//! `<git dir>/writfold/reports/<id>.json`: never in a work tree or the index.
//! Writers hold the KB's write lock; a file is replaced whole.
use super::record::Record;
use crate::error::{KbError, Result};
use crate::write::atomic::Lock;
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// Hex digits of a fingerprint.
const ID_LEN: usize = 16;

/// The drafts of one KB.
#[derive(Clone, Debug)]
pub struct Drafts {
    /// The KB's local state directory (`<git dir>/writfold`).
    state: PathBuf,
}

impl Drafts {
    #[must_use]
    pub fn new(state: &Path) -> Self {
        Drafts {
            state: state.to_owned(),
        }
    }

    /// Held by whoever reads a draft to write it again.
    pub fn lock(&self) -> Result<Lock> {
        Lock::acquire(&self.state)
    }

    /// The lock, unless another writer holds it for longer than a moment:
    /// for a fault, which must not wait.
    pub fn lock_at_once(&self) -> Result<Lock> {
        Lock::within(&self.state, std::time::Duration::from_millis(200))
    }

    fn file(&self, id: &str) -> Result<PathBuf> {
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        if id.len() != ID_LEN || !id.bytes().all(hex) {
            return Err(KbError::Usage(format!(
                "{id:?} is not a report ID ({ID_LEN} hex digits; see `writfold kb reports`)"
            )));
        }
        Ok(self.state.join("reports").join(format!("{id}.json")))
    }

    pub fn load(&self, id: &str) -> Result<Option<Record>> {
        let file = self.file(id)?;
        let text = match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let value = serde_json::from_str(&text).ok();
        match value.as_ref().and_then(Record::from_json) {
            Some(found) if found.id == id => Ok(Some(found)),
            _ => Err(KbError::Usage(format!(
                "{} is not a report",
                file.display()
            ))),
        }
    }

    /// Every readable draft, first seen first.
    #[must_use]
    pub fn all(&self) -> Vec<Record> {
        let Ok(entries) = std::fs::read_dir(self.state.join("reports")) else {
            return Vec::new();
        };
        let mut out: Vec<Record> = entries
            .filter_map(|entry| {
                let name = entry.ok()?.file_name().to_str()?.to_owned();
                self.load(name.strip_suffix(".json")?).ok()?
            })
            .collect();
        let first = |r: &Record| r.seen.first().map(|s| s.at.clone());
        out.sort_by(|a, b| first(a).cmp(&first(b)).then_with(|| a.id.cmp(&b.id)));
        out
    }

    /// The body of a send, written for the client to read.
    pub(super) fn body_file(&self, id: &str, body: &str) -> Result<PathBuf> {
        let file = self.file(id)?.with_extension("body");
        std::fs::create_dir_all(self.state.join("reports"))?;
        std::fs::write(&file, body)?;
        Ok(file)
    }

    /// A file beside the draft `id`, holding `text`, for the operator's
    /// editor.
    pub fn scratch(&self, id: &str, text: &str) -> Result<PathBuf> {
        let file = self.file(id)?.with_extension("edit");
        std::fs::create_dir_all(self.state.join("reports"))?;
        std::fs::write(&file, text)?;
        Ok(file)
    }

    /// Writes the draft whole, or not at all. The caller holds [`Self::lock`].
    pub fn save(&self, record: &Record) -> Result<()> {
        let file = self.file(&record.id)?;
        let dir = self.state.join("reports");
        std::fs::create_dir_all(&dir)?;
        let temporary = dir.join(format!(".{}-{}.tmp", record.id, std::process::id()));
        let mut handle = std::fs::File::create(&temporary)?;
        handle.write_all(format!("{:#}\n", record.to_json()).as_bytes())?;
        handle.sync_all()?;
        std::fs::rename(&temporary, &file)?;
        crate::write::atomic::sync_dir(&dir)
    }
}
