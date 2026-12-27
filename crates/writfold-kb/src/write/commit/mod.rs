//! Writfold commits what it wrote (#1724). Under the KB write lock a verb
//! commits what earlier verbs left, notes its own plan, publishes it and
//! commits it: the blobs and the commit first, then the shared index, then
//! the branch (`spec/KbCommit.tla`). Nothing here fails a write: what cannot
//! be committed is written, noted and said.
mod message;
pub mod note;
mod publish;
pub mod said;
mod steps;

use super::{Op, Probe, Step, atomic};
use crate::defs::{self, Sink, Slot, Value, toml};
use crate::error::Result;
use crate::workspace::Workspace;
use note::{Note, State};
use std::collections::BTreeMap;
use std::path::Path;

/// The KB's own setting of what is committed.
pub const SETTING: &str = ".writfold/kb.toml";
pub const SCHEMA: &str = "writfold-kb/1";

/// How long a writer waits for its turn where each write commits: the
/// writers of one clone queue behind each other's commits.
const TURN: std::time::Duration = std::time::Duration::from_secs(30);

/// What `.writfold/kb.toml` says.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Setting {
    /// No file, or `commit = "none"`: nothing is committed.
    Off,
    EachWrite,
    /// The file asks for something Writfold does not do here: read as
    /// `none`, and why.
    Refused(String),
}

/// The setting of the KB of `ws`.
pub fn setting(ws: &Workspace) -> Setting {
    let text = match crate::files::text(ws.root.join(SETTING)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Setting::Off,
        Err(e) => return Setting::Refused(format!("it does not read: {e}")),
    };
    let below = ws.repo.as_ref().is_some_and(|repo| !repo.prefix.is_empty());
    match parsed(&text) {
        Ok(false) => Setting::Off,
        Ok(true) if below => Setting::Refused(
            "the KB lies below its repository's root, where a commit per write would move the \
             branch you work on"
                .to_owned(),
        ),
        Ok(true) => Setting::EachWrite,
        Err(why) => Setting::Refused(why),
    }
}

/// The file's keys, each a word or a boolean.
fn keys(text: &str) -> std::result::Result<BTreeMap<String, String>, String> {
    let mut sink = Sink::new(SETTING, text);
    let doc = toml::read_in(text, &mut sink, toml::Dialect::Tables);
    if sink.errors() > 0 {
        return Err(defs::why(&sink.report()));
    }
    let mut found = BTreeMap::new();
    for entry in doc.entries {
        let word = match entry.value {
            Slot::Value(value) => match value.value {
                Value::Str(word) => word.text,
                Value::Bool(word) => word.to_string(),
                Value::Int(_) | Value::List(_) | Value::Ints(_) => {
                    return Err(format!("{} is not a word", entry.key.value));
                }
            },
            Slot::Broken => return Err(format!("{} does not read", entry.key.value)),
        };
        found.insert(entry.key.value, word);
    }
    Ok(found)
}

/// Whether the text is a KB's own setting and names no KB: the same path
/// in a project's repository says where its KB is (`kb = "PATH"`).
pub fn is_kb_setting(text: &str) -> bool {
    keys(text).is_ok_and(|keys| {
        keys.get("schema").is_some_and(|schema| schema == SCHEMA) && !keys.contains_key("kb")
    })
}

/// Whether `.writfold/kb.toml` reads: what a guide's example is held to.
pub fn check(text: &str) -> std::result::Result<(), String> {
    parsed(text).map(drop)
}

/// Whether the file's text asks for a commit per write.
fn parsed(text: &str) -> std::result::Result<bool, String> {
    let keys = keys(text)?;
    let known = ["schema", "commit", "sign", "kb"];
    if let Some(key) = keys.keys().find(|key| !known.contains(&key.as_str())) {
        return Err(format!("{key} is not a key of {SCHEMA}"));
    }
    let word = |key: &str| keys.get(key).map(String::as_str);
    if word("schema") != Some(SCHEMA) {
        // A project's pointer at its KB and nothing more.
        return match (word("kb"), keys.len()) {
            (Some(_), 1) => Ok(false),
            _ => Err(format!("schema is not \"{SCHEMA}\"")),
        };
    }
    if !matches!(word("sign"), None | Some("false")) {
        return Err("signed commits are not built yet; write sign = false".to_owned());
    }
    match word("commit") {
        None | Some("none") => Ok(false),
        Some("each-write") => Ok(true),
        Some(other) => Err(format!(
            "commit is \"each-write\" or \"none\", not \"{other}\""
        )),
    }
}

/// Commit files a verb has made itself, outside the write protocol (`kb
/// init`).
pub fn made(ws: &Workspace, verb: &str, ops: &[Op]) -> Result<()> {
    let Some(repo) = (ws.repo.as_ref()).filter(|_| setting(ws) == Setting::EachWrite) else {
        return Ok(());
    };
    let state = repo.git_dir.join("writfold");
    let lock = atomic::Lock::within(&state, TURN)?;
    let note = Note::planned(ws, repo, verb, ops);
    note.save(&state)?;
    steps::Commits::new(ws, repo, &state, crate::write::no_probe).commit(note, State::Own);
    drop(lock);
    Ok(())
}

/// One verb's write: publish `ops`, and commit them where the KB says so.
pub fn apply(ws: &Workspace, state: &Path, verb: &str, ops: &[Op], probe: Probe) -> Result<()> {
    let Some(repo) = (ws.repo.as_ref()).filter(|_| setting(ws) == Setting::EachWrite) else {
        return atomic::apply(&ws.root, state, ops, probe);
    };
    let lock = atomic::Lock::within(state, TURN)?;
    probe(Step::Locked);
    let with = steps::Commits::new(ws, repo, state, probe);
    with.recover();
    let note = Note::planned(ws, repo, verb, ops);
    note.save(state)?;
    probe(Step::Noted);
    if let Err(error) = atomic::apply_held(&ws.root, state, ops, probe, &lock) {
        // What was published before the stop stays noted: the next verb
        // commits it as a part.
        if !note.paths.iter().any(|path| path.published(&ws.root)) {
            note.remove(state);
        }
        return Err(error);
    }
    if !note.paths.is_empty() {
        with.commit(note, State::Own);
    } else {
        note.remove(state);
    }
    drop(lock);
    probe(Step::Unlocked);
    Ok(())
}
