//! A file a shell call wrote, for a scoped stop rule (#754, RFC
//! 2026-12-19-stop-scope): a write found by comparing the tree counts for
//! scope as an edit tool's does. Each file an edit tool did not write gets a
//! ledger line (`"found": "tree"`) that answers for every scoped stop rule
//! in view; a call whose files could not be told gets one line that doubts
//! them all, so the rule is kept. Best effort: a line that cannot be written
//! is a ledger the stop reads as it is.
use super::account::{About, Written, lines};
use super::{Change, edit_of, tree};
use crate::guard::matched::{Call, Loaded};
use crate::guard::stop_scope::{Answers, Phase, answers, doubts};
use crate::guard::ledger;
use crate::workspace::Workspace;
use serde_json::{Map, Value};
use std::path::Path;

fn append(ws: &Workspace, session: &str, line: &Value) {
    if let Some(path) = ledger::path(ws, session) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best effort; the stop reads the ledger as it is"
        )]
        let _ = ledger::append(&path, line);
    }
}

fn stamped(mut line: Value, said: &Answers) -> Value {
    if let Some(map) = line.as_object_mut() {
        map.extend(said.keys());
    }
    line
}

/// The lines for the changed files no edit tool wrote (`judged` says which
/// were), when some scoped stop rule takes one.
pub(super) fn written(
    ws: &Workspace,
    (loaded, input, about): (&Loaded, &Map<String, Value>, &About<'_>),
    (changes, judged): (&[Change<'_>], &[bool]),
    now: i64,
) {
    for (change, _) in changes.iter().zip(judged).filter(|(_, j)| !**j) {
        let Some(top) = change.abs.parent().and_then(tree::top_of) else {
            continue;
        };
        let edit = edit_of(input, &change.abs, &top);
        let said = answers(ws, loaded, &Call::read(&edit, &top, None), Phase::Post);
        if !said.takes() {
            continue;
        }
        let file = Written {
            abs: &change.abs,
            path: &change.path,
            repo: &change.repo,
        };
        for line in lines(about, now, &[file]) {
            append(ws, about.session, &stamped(line, &said));
        }
    }
}

/// One line that doubts every scoped stop rule in view: the call may have
/// written files nobody could tell.
pub(super) fn unknown(
    ws: &Workspace,
    (loaded, about): (&Loaded, &About<'_>),
    (cwd, now): (&Path, i64),
) {
    let said = doubts(loaded, &[cwd.to_path_buf()]);
    if said.rules.is_empty() {
        return;
    }
    let base = Written {
        abs: Path::new(""),
        path: "",
        repo: "",
    };
    if let Some(mut line) = lines(about, now, &[base]).into_iter().next() {
        for key in ["subject", "path", "repo"] {
            line[key] = Value::Null;
        }
        append(ws, about.session, &stamped(line, &said));
    }
}
