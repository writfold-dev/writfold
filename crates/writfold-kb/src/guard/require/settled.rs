//! Flow requirement `record.settled:<id>` (#1888, `FlowCalculus.settled`,
//! `loop_proves_no_claim`, `moved_subject_stales_settled`):
//!
//! A KB record meets `record.settled:<id>` if and ONLY if:
//! 1. It exists in the KB and has **settled provenance** — either:
//!    - operator-settled (`author: operator/...`, `accepted_author: operator/...`,
//!      or kept at matching bytes in `.writfold/kept-acceptances.json`), OR
//!    - verified by a fresh, passing `mechanical` gate receipt about that exact
//!      record digest (`gate run <id> --record <rec_id>`) whose gate definition
//!      and subject scope still match present bytes.
//!
//!    A model finding (`author: model`, whether written directly via `record`,
//!    queued via `propose`, or replayed via `proposals accept` by another model
//!    session) NEVER settles a record requirement, in this run or a later one.
//! 2. Every non-illustrative citation in the record is **fresh** at the cited
//!    subject's present bytes (both committed and working tree): moving the
//!    cited subject stales the settled record immediately.
use super::Owed;
use crate::author::{Stamp, keeping};
use crate::gate::{def, receipt, subject};
use crate::index::query::{self, Rec, Resolved};
use crate::parse::cite::{locator, tokens};
use crate::session::Session;
use crate::stale::{self, Cite, Verdict};
use serde_json::Value;
use std::path::{Path, PathBuf};
use writfold_core::author::Author;
use writfold_core::gate::Outcome;
use writfold_core::guard::Fact;

/// Judge `record.settled:<id>` over `session` at `cwd`.
pub(super) fn judge(session: &Session<'_>, cwd: &Path, id: &str) -> Owed {
    let rec = match query::resolve(&session.conn, id) {
        Ok(Resolved::One(rec)) => *rec,
        Ok(Resolved::None) => {
            return Owed::of(
                Fact::Unmet,
                format!(
                    "record {id} is not in the KB (local notes and pending proposals never meet record.settled:{id})"
                ),
            );
        }
        Ok(Resolved::Many(found)) => {
            let ids: Vec<&str> = found.iter().map(|r| r.id.as_str()).collect();
            return Owed::of(
                Fact::Unknown,
                format!("record.settled:{id} is ambiguous: {}", ids.join(", ")),
            );
        }
        Err(e) => {
            return Owed::of(
                Fact::Unknown,
                format!("cannot resolve record {id} for record.settled:{id}: {e}"),
            );
        }
    };
    let bytes = match crate::files::bytes(session.ws.root.join(&rec.path)) {
        Ok(bytes) => bytes,
        Err(e) => {
            return Owed::of(
                Fact::Unknown,
                format!("cannot read {} for record.settled:{id}: {e}", rec.path),
            );
        }
    };
    let record_digest = receipt::sha(&bytes);
    let author = record_author(&rec, &bytes);
    let operator_settled = is_operator_settled(session, &rec, &bytes, &author);
    let gate_verified =
        !operator_settled && has_fresh_gate_receipt(session, cwd, &rec, &record_digest);
    if !operator_settled && !gate_verified {
        let why = match author.author() {
            Author::Model => format!(
                "record {id} has author: model (a claim, not settled): only a gate-verified receipt or operator-settled record meets record.settled:{id}"
            ),
            Author::Unwitnessed => format!(
                "record {id} is unwitnessed (not settled): only a gate-verified receipt or operator-settled record meets record.settled:{id}"
            ),
            Author::Operator => format!("record {id} is not settled"),
        };
        return Owed::of(Fact::Unmet, why);
    }
    check_citations(session, cwd, id, &rec, &bytes)
}

fn json_author(val: &Value) -> Stamp {
    if let Some(raw) = val.get("author").and_then(Value::as_str) {
        return Stamp::parse_line(Some(raw));
    }
    Stamp::read_json(val)
}

fn record_author(rec: &Rec, bytes: &[u8]) -> Stamp {
    let text = std::str::from_utf8(bytes).unwrap_or_default();
    if rec.path.ends_with(".json") {
        serde_json::from_str::<Value>(text)
            .map(|v| json_author(&v))
            .unwrap_or_else(|_| Stamp::unwitnessed())
    } else {
        Stamp::read_frontmatter_field(text, "author")
    }
}

fn is_operator_settled(session: &Session<'_>, rec: &Rec, bytes: &[u8], author: &Stamp) -> bool {
    if author.author() == Author::Operator {
        return true;
    }
    if rec.path.ends_with(".md") {
        let text = std::str::from_utf8(bytes).unwrap_or_default();
        if Stamp::read_frontmatter_field(text, "accepted_author").author() == Author::Operator {
            return true;
        }
        if rec.kind == "decision"
            && keeping::of_record(&session.ws.root, rec) == keeping::Acceptance::Kept
        {
            return true;
        }
    }
    false
}

/// Whether any run in the KB holds a fresh, passing `mechanical` gate receipt
/// bound to `rec.id` at `record_digest` whose definition and subject scope
/// still match present bytes.
fn has_fresh_gate_receipt(
    session: &Session<'_>,
    cwd: &Path,
    rec: &Rec,
    record_digest: &str,
) -> bool {
    let Some(git) = session.git.as_ref() else {
        return false;
    };
    let Ok(runs) = crate::runs::list_dirs(&session.ws.root) else {
        return false;
    };
    for (run_id, run_dir) in runs {
        let gates_dir = session.ws.root.join(&run_dir).join(receipt::DIR);
        let Ok(entries) = std::fs::read_dir(&gates_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !name.ends_with(".json") || name.starts_with('.') {
                continue;
            }
            let Ok(text) = crate::files::text(&path) else {
                continue;
            };
            let Ok(parsed) = receipt::parse(&text, &run_id, name) else {
                continue;
            };
            if receipt_verifies(session, git, cwd, rec, record_digest, &parsed) {
                return true;
            }
        }
    }
    false
}

fn receipt_verifies(
    session: &Session<'_>,
    git: &writfold_runtime::git::GitExecutable<'_>,
    cwd: &Path,
    rec: &Rec,
    record_digest: &str,
    parsed: &receipt::Receipt,
) -> bool {
    if parsed.class != "mechanical" || parsed.outcome != Outcome::Pass {
        return false;
    }
    let Some(about) = &parsed.record else {
        return false;
    };
    if about.id != rec.id || about.digest != record_digest {
        return false;
    }
    let Some(repo_top) = locate_subject(session, git, cwd, &parsed.repo) else {
        return false;
    };
    let Ok(definition) = def::find_repository(&session.ws.root, Some(&repo_top), &parsed.gate)
    else {
        return false;
    };
    if definition.digest != parsed.definition {
        return false;
    }
    let Ok(Some(sub)) = crate::subject::locate(session.ws, git, Some(&repo_top), &repo_top, None)
    else {
        return false;
    };
    let pats = definition.patterns();
    let wanted = |p: &str| sub.matches(&pats, p);
    let Ok(mut snap) = subject::snapshot_with(&session.ws.look, git, &sub, &wanted) else {
        return false;
    };
    snap.attach(git, session.ws, pats.iter().copied());
    snap.scoped(&pats).digest == parsed.scope
}

fn locate_subject(
    session: &Session<'_>,
    git: &writfold_runtime::git::GitExecutable<'_>,
    cwd: &Path,
    repo_name: &str,
) -> Option<PathBuf> {
    if let Some(found) = stale::repos::locate(Some(session.ws), repo_name, cwd) {
        return Some(found);
    }
    let kb_name = session
        .ws
        .root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    if kb_name.as_deref() == Some(repo_name) {
        return Some(session.ws.root.clone());
    }
    if let Ok(Some(sub)) = crate::subject::locate(session.ws, git, None, cwd, None)
        && sub.name == repo_name
    {
        return Some(sub.top);
    }
    None
}

fn extract_cites(rec: &Rec, bytes: &[u8]) -> Vec<Cite> {
    let text = std::str::from_utf8(bytes).unwrap_or_default();
    let mut cites = Vec::new();
    if rec.path.ends_with(".json") {
        if let Ok(val) = serde_json::from_str::<Value>(text)
            && let Some(items) = val.get("evidence").and_then(Value::as_array)
        {
            for item in items.iter().filter_map(Value::as_str) {
                let found: Vec<_> = tokens(item)
                    .into_iter()
                    .filter(|c| !c.illustrative)
                    .collect();
                let found = if found.is_empty() {
                    locator(item, 1).into_iter().collect()
                } else {
                    found
                };
                for c in found {
                    cites.push(Cite::from_citation(&rec.path, cites.len(), c));
                }
            }
        }
        return cites;
    }
    for c in tokens(text).into_iter().filter(|c| !c.illustrative) {
        cites.push(Cite::from_citation(&rec.path, cites.len(), c));
    }
    cites
}

fn check_citations(session: &Session<'_>, cwd: &Path, id: &str, rec: &Rec, bytes: &[u8]) -> Owed {
    let cites = extract_cites(rec, bytes);
    if cites.is_empty() {
        return Owed::met();
    }
    let checked = match stale::check(session, &cites, false) {
        Ok(checked) => checked,
        Err(e) => {
            return Owed::of(
                Fact::Unknown,
                format!("cannot verify citations of {id} for record.settled:{id}: {e}"),
            );
        }
    };
    for (cite, verdict) in cites.iter().zip(&checked) {
        match &verdict.verdict {
            Verdict::Fresh => {}
            Verdict::Unverifiable(why) => {
                return Owed::of(
                    Fact::Unknown,
                    format!(
                        "record {id} citation {} is unverifiable ({why})",
                        stale::cites::target(&cite.raw)
                    ),
                );
            }
            other => {
                return Owed::of(
                    Fact::Unmet,
                    format!(
                        "record {id} cited subject moved ({} {}): moving the cited subject stales a settled record",
                        other.name(),
                        stale::cites::target(&cite.raw)
                    ),
                );
            }
        }
    }
    if let Some(dirty_why) = check_worktree_dirty(session, cwd, id, &cites) {
        return Owed::of(Fact::Unmet, dirty_why);
    }
    Owed::met()
}

/// Catch uncommitted work-tree edits or deletions on any cited code file so
/// moving a cited subject stales a settled record immediately, before commit.
fn check_worktree_dirty(
    session: &Session<'_>,
    cwd: &Path,
    id: &str,
    cites: &[Cite],
) -> Option<String> {
    let git = session.git.as_ref()?;
    for cite in cites {
        if !matches!(cite.kind.as_deref(), Some("code" | "src")) {
            continue;
        }
        let (Some(repo), Some(cpath)) = (cite.repo.as_deref(), cite.cpath.as_deref()) else {
            continue;
        };
        let Some(top) = locate_subject(session, git, cwd, repo) else {
            continue;
        };
        let Ok(Some(sub)) = crate::subject::locate(session.ws, git, Some(&top), &top, None) else {
            continue;
        };
        let pats = [cpath];
        let wanted = |p: &str| sub.matches(&pats, p);
        if let Ok(snap) = subject::snapshot_with(&session.ws.look, git, &sub, &wanted)
            && snap.scoped(&pats).dirty > 0
        {
            return Some(format!(
                "record {id} cited subject {repo}:{cpath} has uncommitted edits: moving the cited subject stales a settled record"
            ));
        }
    }
    None
}
