//! Which KB a command, a hook or a session is about: one order for all of
//! them (#1676). `--kb`, `$WRITFOLD_KB`, the project's `.writfold/kb.toml`,
//! the nearest KB above the working directory, `~/kb`. The first of these
//! that is there is the answer; one that was named (the first three) and is
//! no KB refuses, and no later one is asked.
use super::{find_repo, is_root};
use crate::error::{KbError, Result};
use std::path::{Path, PathBuf};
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

/// What the order is applied to.
#[derive(Clone, Copy, Debug)]
pub struct Asked<'a> {
    pub flag: Option<&'a Path>,
    /// `$WRITFOLD_KB`; an empty one is unset.
    pub variable: Option<&'a Path>,
    pub cwd: &'a Path,
    pub home: Option<&'a Path>,
}

/// The KB, as written (not canonical) and how it was found; `None` when no
/// candidate is there at all.
pub fn which(asked: Asked<'_>) -> Result<Option<(PathBuf, Via)>> {
    let variable = asked.variable.filter(|p| !p.as_os_str().is_empty());
    let named =
        (asked.flag.map(|p| (p, Via::Flag))).or_else(|| variable.map(|p| (p, Via::Variable)));
    if let Some((path, via)) = named {
        if !is_root(path) {
            return Err(KbError::NoKb(format!(
                "{} holds no inventory/assets/ directory{}",
                path.display(),
                if via == Via::Variable {
                    " (named by WRITFOLD_KB)"
                } else {
                    ""
                }
            )));
        }
        return Ok(Some((path.to_path_buf(), via)));
    }
    if let Some(path) = project(asked.cwd, asked.home)? {
        return Ok(Some((path, Via::Project)));
    }
    if let Some(dir) = asked.cwd.ancestors().find(|dir| is_root(dir)) {
        return Ok(Some((dir.to_path_buf(), Via::Above)));
    }
    let home = asked.home.map(|home| home.join("kb"));
    Ok(home.filter(|kb| is_root(kb)).map(|kb| (kb, Via::Home)))
}

/// The KB the project of `cwd` sets, when it sets one.
fn project(cwd: &Path, home: Option<&Path>) -> Result<Option<PathBuf>> {
    let Some(top) = find_repo(cwd).ok().flatten().map(|repo| repo.work_tree) else {
        return Ok(None);
    };
    let file = top.join(SETTING);
    let refused = |why: String| KbError::NoKb(format!("{} {why}", file.display()));
    let text = match crate::files::text(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(refused(format!("does not read: {e}"))),
    };
    let mut sink = Sink::new(SETTING, &text);
    let doc = toml::read(&text, &mut sink);
    let named = match doc.get("kb").map(|entry| &entry.value) {
        Some(Slot::Value(value)) if sink.errors() == 0 => match &value.value {
            Value::Str(named) => Some(named.text.clone()),
            _ => None,
        },
        _ => None,
    };
    let named = match named {
        Some(named) => named,
        _ => {
            let why = defs::why(&sink.report());
            return Err(refused(format!(
                "has no readable kb = \"path\" line; fix it or pass --kb DIR {why}"
            )));
        }
    };
    let path = top.join(expand(&named, home));
    if !is_root(&path) {
        return Err(refused(format!(
            "sets the KB to {}, which is not a Writfold KB (missing or no inventory/assets/); create it with `writfold kb init`, fix the setting, or pass --kb DIR",
            path.display()
        )));
    }
    Ok(Some(path))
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
