//! `kb why PATH:LINE` (#1405, RFC `2026-12-30-why-path-line`):
//! joins Git blame, indexed commit-seal provenance (`writfold-provenance/1`),
//! KB decisions referencing the path, and gate receipts whose scope covers
//! the path. Reads only through `writfold-records`, `writfold-index`,
//! `writfold-runtime::git`, and `writfold-core` (one-way `kb` boundary, #1395).
use super::why_line_render::{append_decisions, append_gate_receipts, blame_row, provenance_row};
use crate::emit::Answer;
use crate::error::{KbError, Result};
use crate::index::IndexState;
use crate::index::provenance::{self, IndexedHunk};
use crate::session::Session;
use crate::workspace::{GitTool, Repo, budgets, find_repo};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use writfold_core::provenance::{attribution_status, hunk_covers, known_author};
use writfold_runtime::git::{KbRepository, kb_blame_line, kb_diff_tree_u0, start::Programs};

const GRANULARITY: &str =
    "attribution granularity: hunk-level at commit seal time (not character/keystroke-level)";

/// Parsed `git blame --porcelain` result for one line.
pub(super) struct Blame {
    pub(super) commit: String,
    pub(super) orig_line: u32,
    pub(super) orig_path: String,
    pub(super) author: String,
    pub(super) summary: String,
    pub(super) line_text: String,
}

pub(super) struct Lookup {
    pub(super) commit_matches: bool,
    pub(super) content_matches: bool,
    pub(super) has_hop: bool,
    pub(super) hunk: Option<IndexedHunk>,
    pub(super) hops: Vec<(String, String, String)>,
}

/// Answer `writfold kb why PATH:LINE` at `cwd`.
pub fn answer(session: &Session<'_>, cwd: &Path, path: &str, line: u32) -> Result<Answer> {
    let (repo, repo_rel) = resolve_repo_path(cwd, path)?;
    let tool = GitTool::locate()?;
    let blame = git_blame(&tool, &repo, &repo_rel, line)?;
    let index_stale = matches!(session.index, IndexState::Behind(_));
    let found = lookup_provenance(session, &tool, &repo, &blame)?;
    let status = attribution_status(
        found.commit_matches,
        found.content_matches,
        found.has_hop,
        index_stale,
    );
    let has_author = known_author(status);

    let mut out = Answer::default();
    out.notes.push(GRANULARITY.to_owned());
    if index_stale {
        out.notes.push(
            "index is behind: provenance, decisions, and gate receipts may be incomplete"
                .to_owned(),
        );
    }
    out.rows.push(blame_row(&repo_rel, line, &blame));
    out.rows
        .push(provenance_row(status, has_author, &found, &blame));
    append_decisions(session, &repo_rel, &mut out)?;
    append_gate_receipts(session, &repo_rel, &mut out);
    Ok(out)
}

fn resolve_repo_path(cwd: &Path, raw: &str) -> Result<(Repo, String)> {
    let target = if Path::new(raw).is_absolute() {
        Path::new(raw).to_path_buf()
    } else {
        cwd.join(raw)
    };
    let probe = target.parent().filter(|p| p.exists()).unwrap_or(cwd);
    let repo = find_repo(probe)?.ok_or_else(|| {
        KbError::Refused(format!(
            "cannot blame {raw}: {} is not inside a Git repository",
            probe.display()
        ))
    })?;
    let top = std::fs::canonicalize(&repo.work_tree).unwrap_or_else(|_| repo.work_tree.clone());
    let abs = std::fs::canonicalize(&target).unwrap_or(target);
    let rel = abs
        .strip_prefix(&top)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| raw.trim_start_matches("./").replace('\\', "/"));
    Ok((repo, rel))
}

fn kb_repo(repo: &Repo) -> KbRepository<'_> {
    KbRepository {
        git_dir: &repo.git_dir,
        work_tree: Some(&repo.work_tree),
        programs: Programs::Off,
    }
}

fn git_blame(tool: &GitTool, repo: &Repo, repo_rel: &str, line: u32) -> Result<Blame> {
    let git = tool.admit()?;
    let budget = budgets()?;
    let cancelled = AtomicBool::new(false);
    let out = kb_blame_line(&git, kb_repo(repo), repo_rel, line, budget, &cancelled)
        .map_err(|e| KbError::Refused(format!("git blame failed for {repo_rel}:{line}: {e}")))?;
    parse_porcelain(&String::from_utf8_lossy(&out), repo_rel, line)
}

fn parse_porcelain(text: &str, fallback_path: &str, fallback_line: u32) -> Result<Blame> {
    let mut lines = text.lines();
    let header = lines
        .next()
        .ok_or_else(|| KbError::Refused("git blame produced empty output".into()))?;
    let mut parts = header.split_whitespace();
    let commit = parts
        .next()
        .ok_or_else(|| KbError::Refused("git blame header missing commit".into()))?
        .to_owned();
    let orig_line = parts
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(fallback_line);
    let (mut author, mut summary, mut orig_path, mut line_text) = (
        String::new(),
        String::new(),
        fallback_path.to_owned(),
        String::new(),
    );
    for row in lines {
        if let Some(rest) = row.strip_prefix("author ") {
            author = rest.trim().to_owned();
        } else if let Some(rest) = row.strip_prefix("summary ") {
            summary = rest.trim().to_owned();
        } else if let Some(rest) = row.strip_prefix("filename ") {
            orig_path = rest.trim().to_owned();
        } else if let Some(rest) = row.strip_prefix('\t') {
            line_text = rest.to_owned();
        }
    }
    Ok(Blame {
        commit,
        orig_line,
        orig_path,
        author,
        summary,
        line_text,
    })
}

fn lookup_provenance(
    session: &Session<'_>,
    tool: &GitTool,
    repo: &Repo,
    blame: &Blame,
) -> Result<Lookup> {
    let direct = provenance::hunks_for_commit(&session.conn, &blame.commit, &blame.orig_path)?;
    if let Some(hunk) = direct
        .into_iter()
        .find(|h| hunk_covers(h.start_line, h.end_line, blame.orig_line))
    {
        return Ok(Lookup {
            commit_matches: true,
            content_matches: false,
            has_hop: false,
            hunk: Some(hunk),
            hops: Vec::new(),
        });
    }
    if let Some(digest) = blamed_hunk_digest(tool, repo, blame) {
        let mut by_content =
            provenance::hunks_by_digest(&session.conn, &digest, Some(&blame.orig_path))?;
        if by_content.is_empty() {
            by_content = provenance::hunks_by_digest(&session.conn, &digest, None)?;
        }
        if let Some(hunk) = by_content.into_iter().next() {
            return Ok(Lookup {
                commit_matches: false,
                content_matches: true,
                has_hop: false,
                hunk: Some(hunk),
                hops: Vec::new(),
            });
        }
    }
    let hops = provenance::stand_in_hops(&session.conn, &blame.commit)?;
    if let Some((_, target, _)) = hops.last() {
        let target_hunks = provenance::hunks_for_commit(&session.conn, target, &blame.orig_path)?;
        let matched = target_hunks
            .iter()
            .find(|h| hunk_covers(h.start_line, h.end_line, blame.orig_line))
            .cloned()
            .or_else(|| target_hunks.into_iter().next());
        return Ok(Lookup {
            commit_matches: false,
            content_matches: false,
            has_hop: true,
            hunk: matched,
            hops,
        });
    }
    Ok(Lookup {
        commit_matches: false,
        content_matches: false,
        has_hop: false,
        hunk: None,
        hops: Vec::new(),
    })
}

/// Compute `sha256:<hex>` of the added lines of the hunk covering `blame.orig_line`
/// in `blame.commit`, matching the digest written at commit seal time.
fn blamed_hunk_digest(tool: &GitTool, repo: &Repo, blame: &Blame) -> Option<String> {
    let git = tool.admit().ok()?;
    let budget = budgets().ok()?;
    let cancelled = AtomicBool::new(false);
    let out = kb_diff_tree_u0(
        &git,
        kb_repo(repo),
        &blame.commit,
        &blame.orig_path,
        budget,
        &cancelled,
    )
    .ok()?;
    let diff = String::from_utf8_lossy(&out);
    for (start, end, body) in parse_added_hunks(&diff) {
        if hunk_covers(start, end, blame.orig_line) {
            return Some(sha256_prefixed(body.as_bytes()));
        }
    }
    if !blame.line_text.is_empty() {
        let single = format!("{}\n", blame.line_text);
        return Some(sha256_prefixed(single.as_bytes()));
    }
    None
}

/// Extract `(start_line, end_line, added_text)` hunks from a `-U0` unified diff.
fn parse_added_hunks(diff: &str) -> Vec<(u32, u32, String)> {
    let mut out = Vec::new();
    let mut current: Option<(u32, u32, String)> = None;
    for row in diff.lines() {
        if let Some(rest) = row.strip_prefix("@@ ") {
            if let Some(done) = current.take()
                && done.1 >= done.0
            {
                out.push(done);
            }
            if let Some((start, count)) = parse_plus_range(rest)
                && count > 0
            {
                let end = start.saturating_add(count.saturating_sub(1));
                current = Some((start, end, String::new()));
            }
        } else if let Some(added) = row.strip_prefix('+')
            && !row.starts_with("+++ ")
            && let Some((_, _, ref mut buf)) = current
        {
            buf.push_str(added);
            buf.push('\n');
        }
    }
    if let Some(done) = current
        && done.1 >= done.0
    {
        out.push(done);
    }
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
    format!("sha256:{}", crate::hex::hex(&Sha256::digest(bytes)))
}
