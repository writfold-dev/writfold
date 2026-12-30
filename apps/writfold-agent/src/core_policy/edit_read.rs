//! First-look read consult for `edit` (#1584): when an agent has no view
//! of a file from its own `read` or `edit` (it has none, or holds one only
//! by a command's word), the pre-tool site is asked a second time under the
//! same call id with the event a `read` of that path would be. Core's rule
//! matching is unchanged; nothing is recorded as a read.
use super::CorePolicy;
use std::path::{Path, PathBuf};
use writfold_harness::{
    id::AgentId,
    site::{Ruling, Verdict},
    tool::{Call, Kind},
};

/// Paths an `edit` call will read or inspect on disk (excluding `create`,
/// which only makes an absent file).
pub(crate) fn read_targets(call: &Call) -> Vec<String> {
    let args: serde_json::Value = serde_json::from_str(&call.args).unwrap_or_default();
    if let Some(list) = args.get("changes").and_then(serde_json::Value::as_array) {
        let mut paths = Vec::new();
        for item in list {
            if item.get("create").is_some() {
                continue;
            }
            if let Some(path) = item.get("path").and_then(serde_json::Value::as_str) {
                paths.push(path.to_owned());
            }
        }
        return paths;
    }
    if args.get("create").is_some() {
        return Vec::new();
    }
    if call.subject.is_empty() {
        return Vec::new();
    }
    vec![call.subject.clone()]
}

/// Resolve `subject` under `cwd` (or directly if absolute) to the canonical
/// path `Seen` keys on, falling back to the joined path if canonicalize fails.
pub(crate) fn resolve_path(cwd: &Path, subject: &str) -> PathBuf {
    let raw = Path::new(subject);
    let joined = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        cwd.join(raw)
    };
    std::fs::canonicalize(&joined).unwrap_or(joined)
}

/// Order of strictness for combining the edit and read verdicts:
/// `Deny > Ask > Pass`.
fn rank(ruling: Ruling) -> u8 {
    match ruling {
        Ruling::Pass => 0,
        Ruling::Ask(_) => 1,
        Ruling::Deny => 2,
    }
}

/// Combine two verdicts so the stricter answer stands, preserving any
/// injected rows from passing verdicts.
fn stricter(mut edit: Verdict, read: Verdict) -> Verdict {
    if rank(read.decision) > rank(edit.decision) {
        let mut chosen = read;
        chosen.injected.extend(edit.injected);
        chosen
    } else {
        edit.injected.extend(read.injected);
        edit
    }
}

/// For an `edit` call that reads a file for the first time, run the
/// second pre-tool consult as a `read` of each such path under the same
/// call id and return the stricter verdict (#1584).
pub(super) fn edit_first_look(
    policy: &mut CorePolicy,
    agent: u32,
    call: &Call,
    mut verdict: Verdict,
) -> Verdict {
    if call.tool != "edit" {
        return verdict;
    }
    let cwd = policy.cwd_of(agent);
    for path in read_targets(call) {
        let resolved = resolve_path(&cwd, &path);
        if !policy.seen.needs_first_look(AgentId(agent), &resolved) {
            continue;
        }
        let as_read = Call {
            id: call.id,
            agent: call.agent,
            tool: "read".to_owned(),
            kind: Kind::Read,
            subject: path.clone(),
            args: String::new(),
            net: false,
            shows: Vec::new(),
            commit: None,
        };
        let mut read_verdict = policy.pre_sited(agent, &as_read);
        if read_verdict.decision != Ruling::Pass {
            read_verdict.reason = format!(
                "as a read of {path}: an edit of a file you have no view of reads it ({})",
                read_verdict.reason
            );
        }
        verdict = stricter(verdict, read_verdict);
    }
    verdict
}
