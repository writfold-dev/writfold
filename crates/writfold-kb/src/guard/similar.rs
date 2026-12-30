//! Similar-places statement verification (#1884):
//! `similar REPO:PATH:L1-L2`, `none similar <reason>`, and `none found`.
//!
//! A cited place counts ONLY when all three hold:
//! 1. The place exists (file exists and `L1..=L2` is within the file's lines).
//! 2. The file was among the hits of a search recorded in this run's session ledger.
//! 3. The file was read in this run at its present bytes (current SHA-256 digest).
//!
//! Decision logic is routed through the proved
//! [`writfold_core::followed::check_similar`] kernel, distinguishing which
//! condition failed on refusal. `none found` after a cut/truncated search is
//! explicitly marked partial. Nothing ever claims a cited place is relevant.
use super::event::Kind;
use super::ledger;
use crate::workspace::Workspace;
use std::path::Path;
use writfold_core::followed::{SimilarKind, SimilarVerdict, check_similar};

/// One parsed similar-places statement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Statement {
    /// `similar REPO:PATH:L1-L2`
    Cited {
        repo: String,
        path: String,
        start: usize,
        end: usize,
    },
    /// `none similar <reason>`
    NoneSimilar { reason: String },
    /// `none found`
    NoneFound,
}

/// Verified outcome of a similar-places statement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Checked {
    pub verdict: SimilarVerdict,
    /// Human-readable summary or specific refusal reason (never claims relevance).
    pub message: String,
    /// Whether `none found` followed a partial/cut search.
    pub partial: bool,
}

impl Checked {
    /// Whether the statement stands (accepted or accepted-partial).
    pub fn accepted(&self) -> bool {
        matches!(
            self.verdict,
            SimilarVerdict::Accepted | SimilarVerdict::Partial
        )
    }
}

/// Parse one statement: `similar REPO:PATH:L1-L2`, `none similar <reason>`,
/// or `none found`.
pub fn parse(raw: &str) -> Result<Statement, String> {
    let text = raw.trim();
    if text == "none found" {
        return Ok(Statement::NoneFound);
    }
    if let Some(rest) = text.strip_prefix("none similar") {
        let reason = rest.trim().to_owned();
        return Ok(Statement::NoneSimilar { reason });
    }
    if let Some(rest) = text.strip_prefix("similar ") {
        return parse_cited(rest.trim());
    }
    Err(format!(
        "expected `similar REPO:PATH:L1-L2`, `none similar <reason>`, or `none found`; got {text:?}"
    ))
}

fn parse_cited(spec: &str) -> Result<Statement, String> {
    let (repo, after_repo) = spec
        .split_once(':')
        .ok_or_else(|| format!("similar reference {spec:?} must be REPO:PATH:L1-L2"))?;
    let (path, range) = after_repo
        .rsplit_once(':')
        .ok_or_else(|| format!("similar reference {spec:?} must end with :L1-L2"))?;
    if repo.is_empty() || path.is_empty() || path.starts_with('/') || path.contains("..") {
        return Err(format!(
            "similar reference {spec:?} must name a repo and relative path without `..`"
        ));
    }
    let (l1, l2) = range
        .split_once('-')
        .ok_or_else(|| format!("similar line range {range:?} must be L1-L2"))?;
    let start: usize = l1
        .parse()
        .map_err(|_| format!("invalid start line {l1:?} in {spec:?}"))?;
    let end: usize = l2
        .parse()
        .map_err(|_| format!("invalid end line {l2:?} in {spec:?}"))?;
    if start == 0 || end < start {
        return Err(format!(
            "similar line range {start}-{end} must have 1 <= L1 <= L2"
        ));
    }
    Ok(Statement::Cited {
        repo: repo.to_owned(),
        path: path.to_owned(),
        start,
        end,
    })
}

fn after_last_cut(lines: &[ledger::Line]) -> &[ledger::Line] {
    match lines.iter().rposition(|l| l.cut) {
        Some(idx) => &lines[idx + 1..],
        None => lines,
    }
}

fn normalized(path: &str) -> &str {
    path.strip_prefix("./").unwrap_or(path)
}

fn path_matches(recorded: &str, wanted: &str) -> bool {
    let a = normalized(recorded);
    let b = normalized(wanted);
    a == b || a.ends_with(&format!("/{b}"))
}

fn check_exists(repo_root: &Path, rel: &str, start: usize, end: usize) -> (bool, Option<String>) {
    let full = repo_root.join(rel);
    let Ok(text) = crate::files::text(&full) else {
        return (false, None);
    };
    let line_count = text.lines().count();
    if start == 0 || start > end || end > line_count {
        return (false, None);
    }
    let digest = crate::gate::places::digest_file(&full).ok();
    (true, digest)
}

fn check_ledger_evidence(
    lines: &[ledger::Line],
    rel: &str,
    current_digest: Option<&str>,
) -> (bool, bool, bool) {
    let window = after_last_cut(lines);
    let in_hits = window
        .iter()
        .any(|l| l.search_hits.iter().any(|h| path_matches(h, rel)));
    let reads: Vec<&ledger::Line> = window
        .iter()
        .filter(|l| {
            l.kind == Some(Kind::FileRead)
                && (l.path.as_deref().is_some_and(|p| path_matches(p, rel))
                    || path_matches(&l.subject, rel))
        })
        .collect();
    let read = !reads.is_empty();
    let bytes_match =
        current_digest.is_some_and(|now| reads.iter().any(|l| l.digest.as_deref() == Some(now)));
    (in_hits, read, bytes_match)
}

fn last_search_cut(read: &ledger::Read) -> bool {
    if !matches!(read.state, ledger::State::Whole) {
        return true;
    }
    let window = after_last_cut(&read.lines);
    window
        .iter()
        .rev()
        .find(|l| {
            l.tool == "search" || l.tool == "Grep" || !l.search_hits.is_empty() || l.search_cut
        })
        .is_some_and(|l| l.search_cut)
}

/// Verify a similar-places statement against `repo_root` and the session
/// ledger for `session` using the proved [`check_similar`] kernel.
pub fn check(ws: &Workspace, repo_root: &Path, session: &str, stmt: &Statement) -> Checked {
    let read = ledger::path(ws, session)
        .map(|p| ledger::read(&p))
        .unwrap_or(ledger::Read {
            state: ledger::State::Whole,
            lines: Vec::new(),
            scope: Vec::new(),
        });
    check_with_ledger(repo_root, &read, stmt)
}

fn check_cited(
    repo_root: &Path,
    read: &ledger::Read,
    repo: &str,
    path: &str,
    start: usize,
    end: usize,
) -> Checked {
    let (exists, current_digest) = check_exists(repo_root, path, start, end);
    let (in_hits, was_read, bytes_match) =
        check_ledger_evidence(&read.lines, path, current_digest.as_deref());
    let verdict = check_similar(
        SimilarKind::Cited,
        exists,
        in_hits,
        was_read,
        bytes_match,
        false,
        false,
    );
    let label = format!("{repo}:{path}:{start}-{end}");
    let message = match verdict {
        SimilarVerdict::Accepted => {
            format!("similar {label}: exists, in search hits, read at present bytes")
        }
        SimilarVerdict::MissingPlace => format!(
            "similar {label} refused: place does not exist (missing file or line range {start}-{end} out of bounds)"
        ),
        SimilarVerdict::NotInHits => format!(
            "similar {label} refused: place was not among the hits of any search in this run"
        ),
        SimilarVerdict::NotRead => {
            format!("similar {label} refused: place was not read in this run")
        }
        SimilarVerdict::StaleRead => {
            format!("similar {label} refused: file bytes changed since it was read in this run")
        }
        _ => format!("similar {label} refused"),
    };
    Checked {
        verdict,
        message,
        partial: false,
    }
}

/// Verify a similar-places statement directly against a parsed ledger.
pub fn check_with_ledger(repo_root: &Path, read: &ledger::Read, stmt: &Statement) -> Checked {
    match stmt {
        Statement::Cited {
            repo,
            path,
            start,
            end,
        } => check_cited(repo_root, read, repo, path, *start, *end),
        Statement::NoneSimilar { reason } => {
            let verdict = check_similar(
                SimilarKind::NoneSimilar,
                false,
                false,
                false,
                false,
                !reason.trim().is_empty(),
                false,
            );
            let message = match verdict {
                SimilarVerdict::Accepted => format!("none similar ({reason})"),
                _ => "none similar refused: a non-empty reason is required".to_owned(),
            };
            Checked {
                verdict,
                message,
                partial: false,
            }
        }
        Statement::NoneFound => {
            let cut = last_search_cut(read);
            let verdict = check_similar(
                SimilarKind::NoneFound,
                false,
                false,
                false,
                false,
                false,
                cut,
            );
            let (partial, message) = match verdict {
                SimilarVerdict::Partial => (
                    true,
                    "none found (partial: search was cut or truncated)".to_owned(),
                ),
                _ => (false, "none found".to_owned()),
            };
            Checked {
                verdict,
                message,
                partial,
            }
        }
    }
}

/// Extract matched file paths from `search` tool output lines (`rel#L12: ...`
/// or `rel` for `--paths`), deduplicated and bounded.
pub fn extract_search_hits(output: &str) -> Vec<String> {
    let mut hits = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("next:") {
            continue;
        }
        let path = match trimmed.split_once("#L") {
            Some((p, _)) => p,
            None => trimmed.split_once(':').map_or(trimmed, |(p, _)| p),
        };
        let path = normalized(path.trim());
        if !path.is_empty() && !path.contains(' ') && !hits.iter().any(|h| h == path) {
            hits.push(path.to_owned());
            if hits.len() >= 200 {
                break;
            }
        }
    }
    hits
}

/// Extract search hits and truncation flag from a Claude Code `PostToolUse`
/// hook payload for `Grep` or `search`.
pub(crate) fn hook_search_meta(
    input: &serde_json::Map<String, serde_json::Value>,
) -> (Vec<String>, bool) {
    let resp = input.get("tool_response");
    let mut hits = Vec::new();
    if let Some(arr) = resp
        .and_then(|r| r.get("filenames"))
        .and_then(serde_json::Value::as_array)
    {
        for v in arr {
            if let Some(s) = v.as_str() {
                hits.push(s.to_owned());
            }
        }
    } else if let Some(text) = resp
        .and_then(|r| r.get("content").or(Some(r)))
        .and_then(serde_json::Value::as_str)
    {
        hits = extract_search_hits(text);
    }
    let cut = resp
        .and_then(|r| r.get("truncated").or_else(|| r.get("cut")))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    (hits, cut)
}

/// Append a search event carrying its hits and truncation flag to the
/// session ledger when rules/flows want ledger events.
pub(crate) fn record_search(
    ws: &Workspace,
    event: &super::event::SiteEvent,
    cwd: &Path,
    now: i64,
    via: &str,
    hits: &[String],
    cut: bool,
) -> Result<bool, String> {
    if !ledger::wanted(ws, cwd) {
        return Ok(false);
    }
    let session = event.session.as_deref().unwrap_or("");
    let Some(path) = ledger::path(ws, session) else {
        return Err("cannot record search event: no session or KB not under Git".into());
    };
    let mut line = ledger::line_with_search(event, (now, via, cwd), None, hits, cut);
    super::stop_scope::stamp(ws, &mut line, event, (cwd, now));
    ledger::append(&path, &line).map(|()| true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_all_three_forms() {
        assert_eq!(
            parse("similar svc:src/a.rs:10-20"),
            Ok(Statement::Cited {
                repo: "svc".into(),
                path: "src/a.rs".into(),
                start: 10,
                end: 20,
            })
        );
        assert_eq!(
            parse("none similar new endpoint shape"),
            Ok(Statement::NoneSimilar {
                reason: "new endpoint shape".into(),
            })
        );
        assert_eq!(parse("none found"), Ok(Statement::NoneFound));
        assert!(parse("similar svc:../etc/passwd:1-2").is_err());
        assert!(parse("similar svc:src/a.rs:20-10").is_err());
    }
}
