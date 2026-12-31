//! Executing one already-judged look (`read`, `search`, or read-only `kb`)
//! inside `compose` without crediting `Seen` or `saw:` witnesses (#1864).
mod plan;

use super::CoreTools;
use crate::compose::bounds::MAX_VALUE_BYTES;
use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};
use writfold_harness::port::{LookAnswer, LookScript};
use writfold_harness::tool::{Allowed, Call, Coverage, Status};

/// Start a live `compose` script with host-side in-memory edit planning (#1865).
pub(super) fn start_script(tools: &CoreTools, call: &Call) -> Box<dyn LookScript> {
    let planner = plan::HostEditPlanner {
        agent: call.agent,
        tree: tools.edit.tree.clone(),
        kb: tools.edit.kb.clone(),
        trees: tools.trees.clone(),
        work: tools.edit.work.clone(),
    };
    crate::compose::host::ComposeScript::start(
        call,
        tools.compose.proposals.clone(),
        Box::new(planner),
    )
}

/// Execute one judged look inside `compose`.
pub(super) fn run_look(tools: &CoreTools, call: &Call, allowed: &Allowed) -> LookAnswer {
    match call.tool.as_str() {
        "read" => run_read_look(tools, call, allowed),
        "search" => run_search_look(tools, call, allowed),
        "kb" => run_kb_look(tools, call, allowed),
        other => LookAnswer::Error(format!("`{other}` is not offered in compose")),
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Read raw text WITHOUT line numbers, refusing a file beyond its read bound
/// (never silently cutting) and NEVER crediting `Seen`.
fn run_read_look(tools: &CoreTools, call: &Call, allowed: &Allowed) -> LookAnswer {
    let mut plain_call = call.clone();
    if !plain_call.args.contains("plain") {
        plain_call.args = if plain_call.args.trim().is_empty() {
            "plain".to_owned()
        } else {
            format!("{} plain", plain_call.args.trim())
        };
    }
    let detached = crate::tools::Read {
        tree: tools.read.tree.clone(),
        kb: tools.read.kb.clone(),
        trees: tools.read.trees.clone(),
        work: tools.read.work.clone(),
        // Fresh throwaway `Seen`: a read inside compose credits NOTHING.
        seen: crate::seen::Seen::default(),
        retained: tools.read.retained.clone(),
        pins: tools.read.pins.clone(),
        pictures: tools.read.pictures.clone(),
    };
    let outcome =
        writfold_harness::tool::perform(&detached, &plain_call, (allowed, tools), &mut |_| {});
    if outcome.status != Status::Ok {
        return LookAnswer::Error(outcome.text);
    }
    let has_range = !crate::tools::read::form(&plain_call.args).0.is_empty();
    if !has_range && matches!(outcome.receipt.coverage, Coverage::Partial { .. }) {
        return LookAnswer::Error(format!(
            "read({}): file exceeds read bound (partial read refused in compose; pass a range)",
            call.subject
        ));
    }
    if outcome.text.len() > MAX_VALUE_BYTES {
        return LookAnswer::Error(format!(
            "read({}): file exceeds {} byte compose value cap",
            call.subject, MAX_VALUE_BYTES
        ));
    }
    let bytes = outcome.text.len();
    let digest = sha256_hex(outcome.text.as_bytes());
    let value_json = Json::String(outcome.text).to_string();
    LookAnswer::Ok {
        value_json,
        digest,
        bytes,
    }
}

/// Run `search` in process and return structured hits (`[{"path", "line", "text"}]`)
/// or path strings (`["path", ...]`) for `--paths`.
fn run_search_look(tools: &CoreTools, call: &Call, allowed: &Allowed) -> LookAnswer {
    let outcome =
        writfold_harness::tool::perform(&tools.search, call, (allowed, tools), &mut |_| {});
    if outcome.status != Status::Ok {
        return LookAnswer::Error(outcome.text);
    }
    let paths_only = call.subject.starts_with("--paths ");
    let mut items = Vec::new();
    for line in outcome.text.lines() {
        if line.is_empty() || line.starts_with("# ") || line.starts_with("next: ") {
            continue;
        }
        if paths_only {
            items.push(Json::String(line.to_owned()));
        } else if let Some((head, text)) = line.split_once(": ")
            && let Some((path, num)) = head.rsplit_once("#L")
            && let Ok(line_no) = num.parse::<i64>()
        {
            items.push(json!({"path": path, "line": line_no, "text": text}));
        }
    }
    let value_json = Json::Array(items).to_string();
    let bytes = value_json.len();
    let digest = sha256_hex(value_json.as_bytes());
    LookAnswer::Ok {
        value_json,
        digest,
        bytes,
    }
}

/// Run a read-only `kb` verb; refuse any mutating or gate-running `kb` verb.
fn run_kb_look(tools: &CoreTools, call: &Call, allowed: &Allowed) -> LookAnswer {
    if crate::tools::kb::reads::kb_changes(&call.subject) {
        return LookAnswer::Error(format!(
            "kb({:?}): mutating or executing kb verbs are not offered in compose (only read-only kb verbs)",
            call.subject
        ));
    }
    let outcome = writfold_harness::tool::perform(&tools.kb, call, (allowed, tools), &mut |_| {});
    if outcome.status != Status::Ok {
        return LookAnswer::Error(outcome.text);
    }
    let bytes = outcome.text.len();
    let digest = sha256_hex(outcome.text.as_bytes());
    let value_json = Json::String(outcome.text).to_string();
    LookAnswer::Ok {
        value_json,
        digest,
        bytes,
    }
}
