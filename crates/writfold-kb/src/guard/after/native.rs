//! The native harness's report of the files a shell command wrote (RFC
//! 2026-12-19-shell-written-files, "The harness"). Its `run` already
//! observes the tree before and after and attributes what changed, so
//! there is no state to take: the harness hands over the paths the
//! command changed, and the report is the one the hook site makes, through
//! the same kernels ([`writfold_core::guard::after::owed`] and
//! [`writfold_core::guard::after::found`]), the same ledger line
//! (`found: "tree"`), the same guard log entry and the same judgement as
//! an audit rule. `None` for the paths is a command whose changes the
//! harness could not attribute: the report is `unknown`.
use super::account::About;
use super::{Change, rules_for, settle, unknown};
use crate::guard::event;
use crate::guard::matched::Loaded;
use crate::guard::require::Who;
use crate::workspace::Workspace;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use writfold_core::guard::require::Looked;

/// Report a shell call's writes. `input` is the call's canonical event
/// (`SiteEvent::canonical`, with `tool_use_id` the host's call ID), `from`
/// the ledger's length when the call was admitted (an edit tool's write
/// since then was judged at its own call), `wrote` the files the harness
/// attributed to the call, absolute. The text is what the hook site would
/// have put on stderr; the harness may show it to the operator.
pub fn written(
    ws: &Workspace,
    input: &Map<String, Value>,
    wrote: Option<&[PathBuf]>,
    (from, cwd, now): (u64, &Path, i64),
) -> String {
    let mut places = vec![cwd.to_path_buf()];
    places.extend(super::tops(
        &wrote
            .unwrap_or_default()
            .iter()
            .filter_map(|f| f.parent().map(Path::to_path_buf))
            .collect::<Vec<_>>(),
    ));
    let Some(loaded) = Loaded::find(&ws.root, &places, now) else {
        return String::new();
    };
    if !loaded.takes_tree(&places) || !event::is_shell(input) {
        return String::new();
    }
    let text = |k: &str| input.get(k).and_then(Value::as_str).unwrap_or("");
    let who = Who::of(input);
    let via = text(event::VIA);
    let about = About {
        session: text("session_id"),
        call: text("tool_use_id"),
        tool: text("tool_name"),
        who: &who,
        via: (via, via),
    };
    let Some(wrote) = wrote else {
        let why = "the harness could not attribute what the command changed";
        return unknown(ws, &about, (cwd, now), (&loaded, why));
    };
    let mut changes: Vec<Change<'_>> = Vec::new();
    for abs in wrote {
        let Some(top) = abs.parent().and_then(super::tree::top_of) else {
            continue;
        };
        let Ok(rel) = abs.strip_prefix(&top) else {
            continue;
        };
        let name = top
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        changes.push(Change {
            rules: rules_for(&loaded, input, (abs, &top)),
            abs: abs.clone(),
            path: rel.to_string_lossy().into_owned(),
            repo: name,
        });
    }
    settle(
        ws,
        &about,
        now,
        (&changes, from, cwd),
        ((&loaded, input), Looked::Read),
    )
    .unwrap_or_default()
}
