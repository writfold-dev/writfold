//! Commit-seal provenance recording (`writfold-provenance/1`, #1405).
//!
//! When the host seals a local commit inside a KB-backed session, parses the
//! commit's changed hunks (`git diff-tree -r --root -p -U0 --no-renames`),
//! attributes each hunk to the session write calls recorded in [`Seen`] (or
//! marks it `unattributed` for a person's edit or unseen command), and writes
//! a create-only `runs/<YYYY-MM>/<run>/provenance/<commit>.json` record via
//! `writfold_kb::write::publish_provenance`.
use super::git::Git;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use writfold_kb::provenance::{
    ATTRIBUTED, CallRef, ProvenanceHunk, ProvenanceRecord, UNATTRIBUTED, encode,
};

/// Session context needed to record commit-seal provenance.
#[derive(Clone)]
pub struct Context {
    pub session: String,
    pub seen: crate::seen::Seen,
    pub names: crate::tools::Names,
}

/// Record a `writfold-provenance/1` file for `head` in the active KB run, if
/// the session has an open KB run. Returns the KB-relative record path when
/// written, or `None` when no KB run is active or provenance cannot be saved.
pub(super) fn record_seal(
    ctx: &Context,
    kb: &Path,
    git: &Git,
    tree: &Path,
    head: &str,
    committed: &[String],
) -> Option<String> {
    let mut ws = writfold_kb::workspace::discover(Some(kb), tree).ok()?;
    ws.seat.session = writfold_kb::seat::session_id(Some(&ctx.session));
    let run_id = writfold_kb::runs::current_in(&ws)?;
    let diff = git
        .run(&[
            "diff-tree",
            "-r",
            "--root",
            "-p",
            "-U0",
            "--no-commit-id",
            "--no-renames",
            head,
        ])
        .ok()?;
    let diff_text = String::from_utf8_lossy(&diff.out);
    let hunks = build_hunks(ctx, tree, &diff_text);
    let repo_name = tree
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty());
    let rec = ProvenanceRecord {
        commit: head.to_owned(),
        repo: repo_name,
        run: Some(run_id.clone()),
        step: None,
        session: Some(ctx.session.clone()),
        stands_for: None,
        truncated: false,
        hunks,
    };
    let bytes = encode(&rec).into_bytes();
    let written = writfold_kb::write::publish_provenance(&ws, &run_id, head, bytes).ok()?;
    let clear: Vec<PathBuf> = committed.iter().map(|rel| tree.join(rel)).collect();
    ctx.seen.clear_write_calls(&clear);
    Some(written)
}

/// Parse `-U0` diff output into attributed/unattributed provenance hunks.
fn build_hunks(ctx: &Context, tree: &Path, diff: &str) -> Vec<ProvenanceHunk> {
    let mut out = Vec::new();
    let mut cur_path: Option<String> = None;
    let mut cur_hunk: Option<(String, u32, u32, String)> = None;
    let flush = |h: Option<(String, u32, u32, String)>, out: &mut Vec<ProvenanceHunk>| {
        let Some((path, start, end, body)) = h else {
            return;
        };
        if end < start {
            return;
        }
        let digest = sha256_prefixed(body.as_bytes());
        let calls: Vec<CallRef> = ctx
            .seen
            .write_calls_for(&tree.join(&path))
            .into_iter()
            .map(|(call, agent)| CallRef {
                session: ctx.session.clone(),
                call,
                agent: if agent.0 == 0 {
                    "main".to_owned()
                } else {
                    ctx.names.actor_of(agent.0)
                },
            })
            .collect();
        let (attribution, note) = if calls.is_empty() {
            (
                UNATTRIBUTED.to_owned(),
                Some("person or unseen command".to_owned()),
            )
        } else {
            (ATTRIBUTED.to_owned(), None)
        };
        out.push(ProvenanceHunk {
            path,
            start_line: start,
            end_line: end,
            digest,
            attribution,
            calls,
            note,
        });
    };

    for row in diff.lines() {
        if let Some(rest) = row.strip_prefix("+++ b/") {
            flush(cur_hunk.take(), &mut out);
            cur_path = Some(rest.to_owned());
        } else if row.starts_with("+++ ") {
            flush(cur_hunk.take(), &mut out);
            cur_path = None;
        } else if let Some(rest) = row.strip_prefix("@@ ") {
            flush(cur_hunk.take(), &mut out);
            if let (Some(path), Some((start, count))) = (cur_path.clone(), parse_plus_range(rest))
                && count > 0
            {
                let end = start.saturating_add(count.saturating_sub(1));
                cur_hunk = Some((path, start, end, String::new()));
            }
        } else if let Some(added) = row.strip_prefix('+')
            && !row.starts_with("+++ ")
            && let Some((_, _, _, ref mut body)) = cur_hunk
        {
            body.push_str(added);
            body.push('\n');
        }
    }
    flush(cur_hunk.take(), &mut out);
    out
}

fn parse_plus_range(header_rest: &str) -> Option<(u32, u32)> {
    let plus = header_rest
        .split_whitespace()
        .find(|t| t.starts_with('+'))?;
    let spec = plus.strip_prefix('+')?;
    match spec.split_once(',') {
        Some((s, c)) => Some((s.parse().ok()?, c.parse().ok()?)),
        None => Some((spec.parse().ok()?, 1)),
    }
}

fn sha256_prefixed(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{b:02x}");
    }
    format!("sha256:{hex}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seen::Seen;
    use writfold_harness::id::{AgentId, CallId};

    #[test]
    fn build_hunks_attributes_seen_writes_and_marks_unseen_unattributed()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = writfold_runtime::testdir::Dir::new("prov-hunks")?;
        let seen = Seen::default();
        let a_file = dir.join("src/a.rs");
        let b_file = dir.join("src/b.rs");
        std::fs::create_dir_all(dir.join("src"))?;
        std::fs::write(&a_file, "fn a() {}\n")?;
        std::fs::write(&b_file, "fn b() {}\n")?;
        seen.record_write_call(AgentId::MAIN, CallId(5), &a_file);

        let ctx = Context {
            session: "sess-seal".into(),
            seen,
            names: Default::default(),
        };
        let diff = "\
--- /dev/null
+++ b/src/a.rs
@@ -0,0 +1,2 @@
+fn a() {}
+// done
--- /dev/null
+++ b/src/b.rs
@@ -0,0 +1 @@
+fn b() {}
";
        let hunks = build_hunks(&ctx, &dir, diff);
        assert_eq!(hunks.len(), 2);
        assert_eq!(hunks[0].path, "src/a.rs");
        assert_eq!((hunks[0].start_line, hunks[0].end_line), (1, 2));
        assert_eq!(hunks[0].attribution, ATTRIBUTED);
        assert_eq!(hunks[0].calls.len(), 1);
        assert_eq!(hunks[0].calls[0].session, "sess-seal");
        assert_eq!(hunks[0].calls[0].call, 5);
        assert_eq!(hunks[0].calls[0].agent, "main");
        assert_eq!(hunks[0].digest, sha256_prefixed(b"fn a() {}\n// done\n"));

        assert_eq!(hunks[1].path, "src/b.rs");
        assert_eq!((hunks[1].start_line, hunks[1].end_line), (1, 1));
        assert_eq!(hunks[1].attribution, UNATTRIBUTED);
        assert!(hunks[1].calls.is_empty());
        assert_eq!(hunks[1].note.as_deref(), Some("person or unseen command"));
        Ok(())
    }
}
