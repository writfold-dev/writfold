//! Writfold commits what it wrote (#1724). Under the KB write lock a verb
//! commits what earlier verbs left, notes its own plan, publishes it and
//! commits it: the blobs and the commit first, then the shared index, then
//! the branch (`spec/KbCommit.tla`). Nothing here fails a write: what cannot
//! be committed is written, noted and said.
mod message;
pub mod note;
mod publish;
pub mod said;
pub mod secret;
mod steps;

use super::{Op, Probe, Step, atomic};
use crate::defs::{self, Sink, Slot, Value, toml};
use crate::error::Result;
use crate::workspace::Workspace;
use note::{Note, State};
use std::collections::BTreeMap;
use std::path::Path;

/// The KB's own setting of what is committed.
pub use crate::workspace::SETTING;
use crate::workspace::SETTING_SCHEMA as SCHEMA;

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

/// What `.writfold/kb.toml` says for `push` (#1778, #1783).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PushMode {
    Never,
    AfterWrite,
}

/// What `.writfold/kb.toml` says for `proposals` (#1783).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProposalsMode {
    Local,
    Tracked,
}

/// Parsed settings of `.writfold/kb.toml`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Config {
    pub each_write: bool,
    pub push: PushMode,
    pub proposals: ProposalsMode,
    pub accepted_from: Option<Vec<String>>,
    pub reopened_from: Option<Vec<String>>,
    pub settled_from: Option<Vec<String>>,
}

/// The setting of the KB of `ws`.
pub fn setting(ws: &Workspace) -> Setting {
    let text = match crate::files::text(ws.root.join(SETTING)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Setting::Off,
        Err(e) => return Setting::Refused(format!("it does not read: {e}")),
    };
    let below = ws.repo.as_ref().is_some_and(|repo| !repo.prefix.is_empty());
    match parse_config(&text) {
        Ok(cfg) if !cfg.each_write => Setting::Off,
        Ok(_) if below => Setting::Refused(
            "the KB lies below its repository's root, where a commit per write would move the \
             branch you work on"
                .to_owned(),
        ),
        Ok(_) => Setting::EachWrite,
        Err(why) => Setting::Refused(why),
    }
}

/// Read the parsed `.writfold/kb.toml` at `root`, when present and valid.
pub fn config_at(root: &Path) -> Option<Config> {
    let text = crate::files::text(root.join(SETTING)).ok()?;
    parse_config(&text).ok()
}

/// Whether `.writfold/kb.toml` at `root` sets `proposals = "tracked"` (#1783).
pub fn proposals_tracked_at(root: &Path) -> bool {
    config_at(root).is_some_and(|cfg| cfg.proposals == ProposalsMode::Tracked)
}

/// What `.writfold/kb.toml` asks for `push` (`Never` when absent or invalid).
pub fn push_mode(ws: &Workspace) -> PushMode {
    config_at(&ws.root).map_or(PushMode::Never, |cfg| cfg.push)
}

enum EntryVal {
    Word(String),
    List(Vec<String>),
}

/// The file's keys, each a word, boolean, or string list.
fn keys(text: &str) -> std::result::Result<BTreeMap<String, EntryVal>, String> {
    let mut sink = Sink::new(SETTING, text);
    let doc = toml::read_in(text, &mut sink, toml::Dialect::Tables);
    if sink.errors() > 0 {
        return Err(defs::why(&sink.report()));
    }
    let mut found = BTreeMap::new();
    for entry in doc.entries {
        let val = match entry.value {
            Slot::Value(value) => match value.value {
                Value::Str(word) => EntryVal::Word(word.text),
                Value::Bool(word) => EntryVal::Word(word.to_string()),
                Value::List(items) => {
                    EntryVal::List(items.into_iter().map(|s| s.value.text).collect())
                }
                Value::Int(_) | Value::Ints(_) => {
                    return Err(format!("{} is not a word or list", entry.key.value));
                }
            },
            Slot::Broken => return Err(format!("{} does not read", entry.key.value)),
        };
        found.insert(entry.key.value, val);
    }
    Ok(found)
}

fn author_list(
    keys: &BTreeMap<String, EntryVal>,
    key: &str,
) -> std::result::Result<Option<Vec<String>>, String> {
    let Some(val) = keys.get(key) else {
        return Ok(None);
    };
    let raw = match val {
        EntryVal::Word(w) => vec![w.clone()],
        EntryVal::List(list) => list.clone(),
    };
    crate::author::policy::validate_words(key, &raw).map(Some)
}

/// Whether `.writfold/kb.toml` reads: what a guide's example is held to.
pub fn check(text: &str) -> std::result::Result<(), String> {
    parse_config(text).map(drop)
}

/// Parse `.writfold/kb.toml`.
pub fn parse_config(text: &str) -> std::result::Result<Config, String> {
    let keys = keys(text)?;
    let known = [
        "schema",
        "commit",
        "sign",
        "push",
        "proposals",
        "kb",
        "accepted_from",
        "reopened_from",
        "settled_from",
    ];
    if let Some(key) = keys.keys().find(|key| !known.contains(&key.as_str())) {
        return Err(format!("{key} is not a key of {SCHEMA}"));
    }
    let word = |key: &str| match keys.get(key) {
        Some(EntryVal::Word(w)) => Ok(Some(w.as_str())),
        Some(EntryVal::List(_)) => Err(format!("{key} is not a word")),
        None => Ok(None),
    };
    if word("schema")? != Some(SCHEMA) {
        // A project's pointer at its KB and nothing more.
        return match (word("kb")?, keys.len()) {
            (Some(_), 1) => Ok(Config {
                each_write: false,
                push: PushMode::Never,
                proposals: ProposalsMode::Local,
                accepted_from: None,
                reopened_from: None,
                settled_from: None,
            }),
            _ => Err(format!("schema is not \"{SCHEMA}\"")),
        };
    }
    if !matches!(word("sign")?, None | Some("false")) {
        return Err("signed commits are not built yet; write sign = false".to_owned());
    }
    let each_write = match word("commit")? {
        None | Some("none") => false,
        Some("each-write") => true,
        Some(other) => {
            return Err(format!(
                "commit is \"each-write\" or \"none\", not \"{other}\""
            ));
        }
    };
    let push = match word("push")? {
        None | Some("never") => PushMode::Never,
        Some("after-write") => PushMode::AfterWrite,
        Some(other) => {
            return Err(format!(
                "push is \"never\" or \"after-write\", not \"{other}\""
            ));
        }
    };
    let proposals = match word("proposals")? {
        None | Some("local") => ProposalsMode::Local,
        Some("tracked") => ProposalsMode::Tracked,
        Some(other) => {
            return Err(format!(
                "proposals is \"tracked\" or \"local\", not \"{other}\""
            ));
        }
    };
    Ok(Config {
        each_write,
        push,
        proposals,
        accepted_from: author_list(&keys, "accepted_from")?,
        reopened_from: author_list(&keys, "reopened_from")?,
        settled_from: author_list(&keys, "settled_from")?,
    })
}

/// Commit files a verb has made itself, outside the write protocol (`kb
/// init`).
pub fn made(ws: &Workspace, verb: &str, ops: &[Op]) -> Result<()> {
    let Some(repo) = (ws.repo.as_ref()).filter(|_| setting(ws) == Setting::EachWrite) else {
        return Ok(());
    };
    secret::guard(ws, ops)?;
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
    commit_locked(ws, repo, state, verb, ops, probe)
}

/// Like [`apply`], but also commits the plan when `ops` itself creates or
/// updates `.writfold/kb.toml` with `commit = "each-write"` (`kb migrate`, #1783).
pub fn apply_migrating(
    ws: &Workspace,
    state: &Path,
    verb: &str,
    ops: &[Op],
    probe: Probe,
) -> Result<()> {
    let Some(repo) = &ws.repo else {
        return atomic::apply(&ws.root, state, ops, probe);
    };
    let enables = setting(ws) == Setting::EachWrite
        || (repo.prefix.is_empty()
            && ops.iter().any(|op| match op {
                Op::Create { path, bytes } | Op::Replace { path, bytes, .. } if path == SETTING => {
                    std::str::from_utf8(bytes)
                        .ok()
                        .and_then(|t| parse_config(t).ok())
                        .is_some_and(|c| c.each_write)
                }
                _ => false,
            }));
    if !enables {
        return atomic::apply(&ws.root, state, ops, probe);
    }
    commit_locked(ws, repo, state, verb, ops, probe)
}

fn commit_locked(
    ws: &Workspace,
    repo: &crate::workspace::Repo,
    state: &Path,
    verb: &str,
    ops: &[Op],
    probe: Probe,
) -> Result<()> {
    secret::guard(ws, ops)?;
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
