//! Why a command's changes are unknown, and the one step for it (#1065). A
//! result never says `changes unknown` without its cause after it.
use super::inventory::Inventory;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use writfold_harness_view::decide;

/// What kept the changes from being known.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Why {
    /// The walk stopped at its limit; most of what it saw was in `folder`
    /// (empty: in no one folder).
    Limit {
        limit: usize,
        folder: PathBuf,
        under: usize,
    },
    /// Git did not say what it ignores: in time (`late`), or at all.
    GitSilent { late: bool },
    /// An entry that could not be read.
    Unreadable { path: PathBuf, why: String },
    /// The command was stopped.
    Stopped,
    /// The tree was not as the last command left it.
    Moved,
}

impl Why {
    /// The cause for a command that ran between `before` and `after`: what an
    /// inventory lacked, else that it was stopped (`cut`), else that someone
    /// else moved the tree.
    pub(super) fn of(before: &Inventory, after: &Inventory, cut: bool) -> Self {
        let lacked = before.why.as_ref().or(after.why.as_ref());
        match lacked {
            Some(why) => why.clone(),
            None if cut => Why::Stopped,
            None => Why::Moved,
        }
    }

    fn cause(&self) -> String {
        match self {
            Why::Limit {
                limit,
                folder,
                under,
            } => {
                let limit = grouped(*limit);
                if folder.as_os_str().is_empty() {
                    return format!("the inventory stopped at {limit} entries");
                }
                format!(
                    "the inventory stopped at {limit} entries, in {}/ ({} entries seen there, not ignored by Git)",
                    named(folder),
                    grouped(*under)
                )
            }
            Why::GitSilent { late: true } => format!(
                "Git did not say what it ignores within {} s",
                super::super::ignored::PATIENCE.as_secs()
            ),
            Why::GitSilent { late: false } => "Git failed when asked what it ignores".to_owned(),
            Why::Unreadable { path, why } => format!("could not read {} ({why})", named(path)),
            Why::Stopped => "the command was stopped before it finished".to_owned(),
            Why::Moved => "the tree differs from where the last command left it, so the change is not attributed to this command".to_owned(),
        }
    }

    /// The step for this cause. None widens what a command may do.
    fn step(&self) -> String {
        match self {
            Why::Limit { folder, .. } if folder.as_os_str().is_empty() => {
                "ignore in .gitignore what Git should not track".to_owned()
            }
            Why::Limit { folder, .. } => format!(
                "if Git should not track {}/, ignore it in .gitignore; changes in it are then not observed",
                named(folder)
            ),
            Why::GitSilent { late: true } => "run the command again".to_owned(),
            Why::GitSilent { late: false } => {
                "run `git status` to see why Git fails here".to_owned()
            }
            Why::Unreadable { .. } => {
                "if Git should not track it, ignore it in .gitignore; else make it readable"
                    .to_owned()
            }
            Why::Stopped => "see what it changed with `git status`".to_owned(),
            Why::Moved => "run the command again".to_owned(),
        }
    }

    /// The lines of a result: the session's first in full, a later one in one
    /// line with the cause.
    pub(super) fn lines(&self, told: &AtomicBool) -> String {
        let first = !told.swap(true, Ordering::SeqCst);
        let step = match first {
            true => format!("next: {}\n", self.step()),
            false => String::new(),
        };
        format!("changes unknown: {}\n{step}", self.cause())
    }
}

/// A name from the tree, with nothing in it that draws.
fn named(path: &Path) -> String {
    decide::escape(&path.display().to_string())
}

/// `200,000`.
fn grouped(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && digits.len().saturating_sub(at).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The folder that holds most of what a cut walk saw: from the top, down
/// into a folder while it holds more than half of its parent, and at least
/// into the largest at the top. Empty when the top holds no folder.
pub(super) fn biggest<'a>(seen: impl Iterator<Item = &'a PathBuf>) -> (PathBuf, usize) {
    let mut under: BTreeMap<&Path, usize> = BTreeMap::new();
    let mut total = 0_usize;
    for path in seen {
        total = total.saturating_add(1);
        for folder in path.ancestors().skip(1) {
            let count = under.entry(folder).or_default();
            *count = count.saturating_add(1);
        }
    }
    let (mut at, mut held) = (Path::new(""), total);
    loop {
        let child = (under.iter())
            .filter(|(path, _)| !path.as_os_str().is_empty() && path.parent() == Some(at))
            .max_by_key(|(_, count)| **count);
        match child {
            Some((path, count)) if at.as_os_str().is_empty() || count.saturating_mul(2) > held => {
                (at, held) = (path, *count);
            }
            _ => return (at.to_path_buf(), held),
        }
    }
}

#[cfg(test)]
mod tests;
