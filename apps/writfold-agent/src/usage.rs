//! The record of use by day (#883): one line for each response of any
//! agent, in files of the operator's outside every repository. A line holds
//! the time, the operator's date, the provider, the sign-in mode, the model
//! and the counts the provider reported: never a path, a repository, a
//! session, a prompt, an account or a key.
//!
//! Nothing here reaches the engine or a request. A write that fails is kept
//! for `/usage` to show, and the turn goes on.
pub mod codex;
pub mod day;
pub mod fold;
pub mod left;
pub mod line;
pub mod quota;
pub mod quotas;
pub mod read;
pub mod shown;

use line::Line;
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};
use writfold_harness::event::{Stated, Used};
use writfold_harness_view::usage::Record as Shown;

/// The first line of every file of the record.
const HEADER: &str = r#"{"schema":"writfold-usage/1"}"#;

/// The record, shared by the thread that writes and the screen that reads.
#[derive(Clone, Default)]
pub struct Record {
    /// Where its files are; none when it is off.
    dir: Option<PathBuf>,
    failed: Arc<Mutex<Option<String>>>,
    folded: Arc<OnceLock<()>>,
}

/// `$XDG_STATE_HOME/writfold/usage`, else `~/.local/state/writfold/usage`.
/// A relative `XDG_STATE_HOME` is not one (the XDG specification).
pub fn place(state: Option<PathBuf>, home: Option<&Path>) -> Option<PathBuf> {
    let state = state.filter(|dir| dir.is_absolute());
    let state = state.or_else(|| Some(home?.join(".local/state")))?;
    Some(state.join("writfold/usage"))
}

impl Record {
    pub fn at(dir: PathBuf) -> Self {
        Record {
            dir: Some(dir),
            ..Record::default()
        }
    }

    /// The record of this operator; one that writes nothing when a harness
    /// file of theirs or the project's says `[usage] record = false`.
    pub fn open(project: &[PathBuf]) -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let enabled = crate::standings::records(home.as_deref(), project);
        Self::open_enabled(enabled)
    }

    pub fn open_enabled(enabled: bool) -> Self {
        if !enabled {
            return Record::default();
        }
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let state = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from);
        match place(state, home.as_deref()) {
            Some(dir) => Record::at(dir),
            None => {
                let record = Record::default();
                record.fail("there is no home folder to keep it in".to_owned());
                record
            }
        }
    }

    /// Whether there are files of it.
    pub fn keeps(&self) -> bool {
        self.dir.is_some()
    }

    /// Why the last response was not recorded, if it was not.
    pub fn failed(&self) -> Option<String> {
        let held = self.failed.lock().unwrap_or_else(PoisonError::into_inner);
        held.clone()
    }

    fn fail(&self, why: String) {
        *self.failed.lock().unwrap_or_else(PoisonError::into_inner) = Some(why);
    }

    /// The record as `/usage` draws it, read now. The screen calls this off
    /// its own thread.
    pub fn shown(&self) -> Shown {
        let Some(dir) = &self.dir else {
            return match self.failed() {
                Some(why) => Shown::Unreadable(why),
                None => Shown::Off,
            };
        };
        shown::shown(dir, &day::local(crate::auth::now()))
    }

    /// One response that arrived now (default provider).
    #[cfg(test)]
    pub fn add(&self, via: &str, model: &str, used: Used, stated: Option<&Stated>) {
        self.add_for(crate::auth::OPENAI.id, via, model, used, stated);
    }

    /// One response from `provider` that arrived now (#1126).
    pub fn add_for(
        &self,
        provider: &str,
        via: &str,
        model: &str,
        used: Used,
        stated: Option<&Stated>,
    ) {
        if self.dir.is_none() {
            return;
        }
        let now = crate::auth::now();
        self.put(&Line::response_for(
            now,
            day::local(now),
            provider,
            via,
            model,
            used,
            stated,
        ));
    }

    /// Append `line` to its month's file. The first of a run folds the old
    /// months too.
    pub fn put(&self, line: &Line) {
        let Some(dir) = &self.dir else {
            return;
        };
        let written = append(dir, line);
        match &written {
            Ok(()) => {
                self.folded.get_or_init(|| fold::old(dir, &line.day));
                *self.failed.lock().unwrap_or_else(PoisonError::into_inner) = None;
            }
            Err(why) => self.fail(why.to_string()),
        }
    }
}

/// A file name no other writer uses, for a file that is moved into place.
fn temporary(dir: &Path) -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    dir.join(format!(".new-{}-{n}", std::process::id()))
}

/// A new private file holding `text`, at a name of its own.
fn written(dir: &Path, text: &str) -> io::Result<PathBuf> {
    let path = temporary(dir);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    file.write_all(text.as_bytes())?;
    Ok(path)
}

/// The month's file, made with its header if it is not there. It appears
/// whole, so of two sessions that make it at once neither can write a line
/// above the header.
fn create(dir: &Path, path: &Path) -> io::Result<()> {
    let new = written(dir, &format!("{HEADER}\n"))?;
    let linked = fs::hard_link(&new, path);
    fs::remove_file(&new)?;
    match linked {
        Err(why) if why.kind() != io::ErrorKind::AlreadyExists => Err(why),
        _ => Ok(()),
    }
}

/// Whether the file's first line is this version's header.
fn ours(file: &File) -> io::Result<bool> {
    let mut first = String::new();
    BufReader::new(file.take(HEADER.len() as u64 + 1)).read_line(&mut first)?;
    Ok(first.trim_end_matches('\n') == HEADER)
}

/// Whether the file stops inside a line: a write was cut.
fn torn(file: &mut File) -> io::Result<bool> {
    let mut last = *b"\n";
    if file.seek(SeekFrom::End(0))? > 0 {
        file.seek(SeekFrom::End(-1))?;
        file.read_exact(&mut last)?;
    }
    Ok(last != *b"\n")
}

/// One `write` of one whole line to a file opened for appending: the lines
/// of two sessions never mix. After a cut line, a new one starts first; a
/// session that looks while another is writing may take that for a cut and
/// leave an empty line, which the reader passes over.
fn append(dir: &Path, line: &Line) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    let month = line.day.get(..7).unwrap_or(&line.day);
    let path = dir.join(format!("{month}.jsonl"));
    if !path.try_exists()? {
        create(dir, &path)?;
    }
    if !fs::metadata(&path)?.is_file() {
        return Err(io::Error::other("the month's file is not a file"));
    }
    let mut file = OpenOptions::new().read(true).append(true).open(&path)?;
    if !ours(&file)? {
        let why = "the month's file was not written by this version";
        return Err(io::Error::other(why));
    }
    let start = if torn(&mut file)? { "\n" } else { "" };
    let text = format!("{start}{}\n", line.written());
    whole(&mut file, &text)
}

/// `text` in one `write`: a second would let another session's line into
/// the middle of this one.
fn whole(out: &mut impl Write, text: &str) -> io::Result<()> {
    if out.write(text.as_bytes())? != text.len() {
        let why = "only part of the line was written";
        return Err(io::Error::new(io::ErrorKind::WriteZero, why));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
