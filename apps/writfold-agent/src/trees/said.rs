//! The lines that say what a child's tree did not record.
use super::ending::Moved;
use super::left::capped;
use super::short;
use crate::quoted::quoted;
use std::path::{Path, PathBuf};
use writfold_harness::id::AgentId;

fn named(paths: &[String]) -> String {
    let named: Vec<String> = paths.iter().map(|path| quoted(path)).collect();
    capped(&named)
}

fn at(path: &Path) -> String {
    quoted(&path.display().to_string())
}

fn paths(trees: &[PathBuf]) -> String {
    let paths: Vec<String> = trees.iter().map(|tree| at(tree)).collect();
    capped(&paths)
}

/// What is said at a start where sessions now over have left trees that no
/// line has named: those, and how many are kept in all.
pub(super) fn left_behind(new: &[PathBuf], all: usize, under: &Path) -> Option<String> {
    (!new.is_empty()).then(|| {
        format!(
            "kept from an earlier session, a child's tree with what it wrote: {}; {all} kept in all, under {}; `writfold trees list` shows them",
            paths(new),
            at(under)
        )
    })
}

/// What is said as the program leaves of the trees this session keeps.
pub(super) fn kept(trees: &[PathBuf]) -> Option<String> {
    (!trees.is_empty()).then(|| {
        format!(
            "kept, with work that is in no commit of yours: {}",
            paths(trees)
        )
    })
}

/// What is said of a sealed commit nobody took.
pub(super) fn not_adopted(agent: AgentId, path: &Path, pick: &str) -> String {
    format!(
        "agent {}'s work was not adopted: its tree is kept, in {}; next: `git cherry-pick -n {pick}`",
        agent.0,
        at(path)
    )
}

/// How many trees are kept, where, and what shows them.
pub(super) fn in_all(all: usize, under: &Path) -> String {
    format!(
        "children's trees kept: {all}, under {}; `writfold trees list` shows them",
        at(under)
    )
}

/// What an `adopt` says of a child whose commit could not be made.
pub(super) fn commit_failed(path: &Path) -> String {
    format!("its commit failed; what it wrote is in {}", at(path))
}

/// What Git said, quoted, the first five lines of it.
pub(super) fn git_said(why: &str) -> String {
    let lines: Vec<&str> = why.lines().collect();
    let mut out: Vec<String> = lines.iter().take(5).map(|line| quoted(line)).collect();
    if lines.len() > 5 {
        out.push(format!("and {} more lines", lines.len() - 5));
    }
    out.join("\n# ")
}

/// What is said of the tree of a child the session ended under.
pub(super) fn still_running(agent: AgentId, path: &Path) -> String {
    format!(
        "agent {} had not finished: its tree is kept, in {}",
        agent.0,
        at(path)
    )
}

/// What is said as a tree is made.
pub(super) fn not_in_the_snapshot(left_out: &[String]) -> Option<String> {
    (!left_out.is_empty()).then(|| {
        format!(
            "left out of this agent's tree, as your tree holds them: {}",
            named(left_out)
        )
    })
}

/// The report's `line` of a sealed tree at `path`, with what the snapshot
/// left out, what the tree holds that its commit does not, and whether it
/// is kept.
pub(super) fn sealed(
    line: String,
    snapshot: &[String],
    (still, ignored): (&[String], &[String]),
    (keep, committed, path): (bool, bool, &Path),
) -> String {
    let mut out = line;
    if !snapshot.is_empty() {
        out.push_str(&format!(
            "\n# left out when the tree was made: {}",
            named(snapshot)
        ));
    }
    if !ignored.is_empty() {
        let fate = match (keep, committed) {
            (true, _) => "",
            (false, true) => " and go with it when it is adopted",
            (false, false) => " and go with it when the session ends",
        };
        out.push_str(&format!(
            "\n# ignored by the repository's rules, so not in the commit ({}): {}; they are in the tree at {}{fate}",
            ignored.len(),
            named(ignored),
            at(path)
        ));
    }
    if !still.is_empty() {
        out.push_str(&format!("\n# left out of the commit: {}", named(still)));
    }
    if keep {
        out.push_str(&format!("\n# the tree is kept, in {}", at(path)));
    }
    out
}

/// Why a tree whose HEAD left where it began is kept.
pub(super) fn moved(moved: &Moved) -> String {
    let head = moved.head.as_deref().map_or("unreadable", short);
    match moved.held {
        true => format!("its HEAD ({head}) is not what the tree began from"),
        false => format!("its HEAD ({head}) is in no branch and not what the tree began from"),
    }
}
