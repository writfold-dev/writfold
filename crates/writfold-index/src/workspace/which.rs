//! Which KB a command, a hook or a session is about: one order for all of
//! them (#1676). `--kb`, `$WRITFOLD_KB`, the project's `.writfold/kb.toml`,
//! the nearest KB above the working directory, `~/kb`. The first of these
//! that is there is the answer; one that was named (the first three) and is
//! no KB refuses, and no later one is asked.
//!
//! Who asks is part of the question. A hook speaks without having been
//! called, and `~/kb`'s rules would then refuse calls in every folder
//! whose owner never chose a KB: a hook stops at the nearest KB above.
use super::{find_repo, is_root};
use crate::error::{KbError, Result};
use std::path::{Path, PathBuf};
use writfold_core::which::{Candidate, Choice, State, choose};
use writfold_sources::defs::{self, Sink, doc::Slot, doc::Value, toml};

/// The project setting: `<Git top-level>/.writfold/kb.toml`.
pub const SETTING: &str = ".writfold/kb.toml";

/// Where the KB path came from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Via {
    Flag,
    Variable,
    Project,
    Above,
    Home,
}

/// Who asks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Asker {
    Person,
    /// A hook or a guard: it is not answered from `~/kb`.
    Hook,
}

/// What the order is applied to.
#[derive(Clone, Copy, Debug)]
pub struct Asked<'a> {
    pub flag: Option<&'a Path>,
    /// `$WRITFOLD_KB`; an empty one is unset.
    pub variable: Option<&'a Path>,
    pub cwd: &'a Path,
    pub home: Option<&'a Path>,
    pub asker: Asker,
}

/// What [`which_or_create`] decided over the ordered candidates (#1694).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Decision {
    Use(PathBuf, Via),
    Create(PathBuf),
    None,
}

struct Entry {
    path: PathBuf,
    via: Via,
    candidate: Candidate,
    why: String,
}

fn named_state(path: &Path) -> State {
    if is_root(path) {
        State::Kb
    } else {
        State::NotKb
    }
}

fn home_state(path: &Path) -> State {
    if is_root(path) {
        State::Kb
    } else if path.exists() {
        State::NotKb
    } else {
        State::Absent
    }
}

/// The KB, as written (not canonical) and how it was found; `None` when no
/// candidate is there at all.
pub fn which(asked: Asked<'_>) -> Result<Option<(PathBuf, Via)>> {
    match which_or_create(asked, false)? {
        Decision::Use(path, via) => Ok(Some((path, via))),
        Decision::Create(_) | Decision::None => Ok(None),
    }
}

fn entry(path: PathBuf, via: Via, named: bool, state: State, why: String) -> Entry {
    let candidate = Candidate { named, state };
    Entry {
        path,
        via,
        candidate,
        why,
    }
}

/// Decide over the ordered candidates via the proved `writfold_core::which::choose`
/// kernel (#1694). When `may_create` is true, an absent trailing `~/kb` returns
/// [`Decision::Create`] and a non-KB trailing `~/kb` refuses.
pub fn which_or_create(asked: Asked<'_>, may_create: bool) -> Result<Decision> {
    let mut entries = Vec::new();
    if let Some(p) = asked.flag {
        let why = format!("{} holds no inventory/assets/ directory", p.display());
        entries.push(entry(p.to_path_buf(), Via::Flag, true, named_state(p), why));
    }
    if let Some(p) = asked.variable.filter(|p| !p.as_os_str().is_empty()) {
        let why = format!(
            "{} holds no inventory/assets/ directory (named by WRITFOLD_KB)",
            p.display()
        );
        entries.push(entry(
            p.to_path_buf(),
            Via::Variable,
            true,
            named_state(p),
            why,
        ));
    }
    if let Some(e) = project_entry(asked.cwd, asked.home) {
        entries.push(e);
    }
    if let Some(dir) = asked.cwd.ancestors().find(|dir| is_root(dir)) {
        entries.push(entry(
            dir.to_path_buf(),
            Via::Above,
            false,
            State::Kb,
            String::new(),
        ));
    }
    if asked.asker == Asker::Person
        && let Some(home) = asked.home
    {
        let kb = home.join("kb");
        let why = format!(
            "{} exists but is not a Writfold KB; run `writfold kb init` there, or pass --kb DIR",
            kb.display()
        );
        let st = home_state(&kb);
        entries.push(entry(kb, Via::Home, false, st, why));
    }
    let candidates: Vec<Candidate> = entries.iter().map(|e| e.candidate).collect();
    match choose(&candidates, may_create) {
        Choice::Use(i) => Ok(Decision::Use(entries[i].path.clone(), entries[i].via)),
        Choice::Create(i) => Ok(Decision::Create(entries[i].path.clone())),
        Choice::Refuse(i) => Err(KbError::NoKb(entries[i].why.clone())),
        Choice::None => Ok(Decision::None),
    }
}

/// The KB the project of `cwd` sets, when a project setting file is present.
fn project_entry(cwd: &Path, home: Option<&Path>) -> Option<Entry> {
    let top = find_repo(cwd).ok().flatten().map(|repo| repo.work_tree)?;
    let file = top.join(SETTING);
    let refused = |why: String| format!("{} {why}", file.display());
    let text = match crate::files::text(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            return Some(Entry {
                why: refused(format!("does not read: {e}")),
                path: file,
                via: Via::Project,
                candidate: Candidate {
                    named: true,
                    state: State::Unreadable,
                },
            });
        }
    };
    if own_setting(&text) {
        return None;
    }
    let mut sink = Sink::new(SETTING, &text);
    let doc = toml::read(&text, &mut sink);
    let named = match doc.get("kb").map(|entry| &entry.value) {
        Some(Slot::Value(value)) if sink.errors() == 0 => match &value.value {
            Value::Str(named) => Some(named.text.clone()),
            _ => None,
        },
        _ => None,
    };
    let Some(named) = named else {
        let why = defs::why(&sink.report());
        return Some(Entry {
            why: refused(format!(
                "has no readable kb = \"path\" line; fix it or pass --kb DIR {why}"
            )),
            path: file,
            via: Via::Project,
            candidate: Candidate {
                named: true,
                state: State::Unreadable,
            },
        });
    };
    let path = top.join(expand(&named, home));
    Some(Entry {
        why: refused(format!(
            "sets the KB to {}, which is not a Writfold KB (missing or no inventory/assets/); create it with `writfold kb init`, fix the setting, or pass --kb DIR",
            path.display()
        )),
        candidate: Candidate {
            named: true,
            state: named_state(&path),
        },
        path,
        via: Via::Project,
    })
}

/// The schema of a KB's own setting, at the path a project uses to name its
/// KB.
pub const SCHEMA: &str = "writfold-kb/1";

/// Whether the file is a KB's own setting and names no KB.
fn own_setting(text: &str) -> bool {
    let mut sink = Sink::new(SETTING, text);
    let doc = toml::read_in(text, &mut sink, toml::Dialect::Tables);
    let schema = matches!(
        doc.get("schema").map(|entry| &entry.value),
        Some(Slot::Value(value)) if matches!(&value.value, Value::Str(word) if word.text == SCHEMA)
    );
    sink.errors() == 0 && schema && doc.get("kb").is_none()
}

/// `~` and `~/rest` expanded against `home`.
fn expand(text: &str, home: Option<&Path>) -> PathBuf {
    match (text, home) {
        ("~", Some(home)) => home.to_path_buf(),
        (_, Some(home)) => {
            (text.strip_prefix("~/")).map_or_else(|| PathBuf::from(text), |rest| home.join(rest))
        }
        _ => PathBuf::from(text),
    }
}

/// The `~/kb` a person's command is answered from when nothing names a KB
/// and none is above: the command says so, since nothing else would.
pub fn fallback(cwd: &Path) -> Option<PathBuf> {
    match which_here(None, cwd, Asker::Person) {
        Ok(Some((root, Via::Home))) => Some(root),
        _ => None,
    }
}

/// [`which`] with this process's variable and home folder.
pub(super) fn which_here(
    flag: Option<&Path>,
    cwd: &Path,
    asker: Asker,
) -> Result<Option<(PathBuf, Via)>> {
    let variable = std::env::var_os("WRITFOLD_KB").map(PathBuf::from);
    let home = std::env::var_os("HOME").map(PathBuf::from);
    which(Asked {
        flag,
        variable: variable.as_deref(),
        cwd,
        home: home.as_deref(),
        asker,
    })
}
