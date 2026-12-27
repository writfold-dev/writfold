//! `--at COMMIT` (#43, RFC 2026-11-20-links-from-trailers-and-at-commit):
//! a read verb answered from the KB as it was at a commit.
//!
//! The commit is resolved by Git (`rev-parse --verify`); one that does not
//! resolve, or a commit at which the KB root holds no `inventory/assets/`,
//! is a refusal (exit 3), never the current answer. The KB's files at that
//! commit are read from Git's objects (`ls-tree`, `cat-file --batch`) into
//! a scratch directory under the system's temporary directory, removed
//! when the answer is rendered, and indexed in memory. Symlinks are never
//! materialized: KB inputs at those paths count as unreadable. Nothing is
//! checked out: the work tree, Git's index and the KB's own index file are not
//! read or written. The scratch KB is outside Git, so the parts of an
//! answer that are about today (the current run, the behind-remote line)
//! are left out.
//!
//! No citation verdict is shown (law A, `Calculus.asOf_elsewhere_unknown`):
//! this machine's cached checks and the committed receipts were judged
//! against other snapshots, none at the commit asked about
//! ([`crate::session::Session::shown`]). The answer says so in a note.
//! Tested, not proved: resolving, listing, reading and writing files.
use crate::emit::Answers as _;
use crate::emit::{Frame, Output};
use crate::error::{KbError, Result};
use crate::hex::hex;
use crate::index::{IndexState, Pin, build, derive, pin_material};
use crate::layout::classify;
use crate::session::Session;
use crate::workspace::{CANCELLED, GitTool, Workspace, budgets};
use crate::{Request, Verb};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use writfold_domain::GitObjectId;
use writfold_runtime::git::{kb_commit, pinned_blobs, pinned_tree_and_links};

/// Answer `inner` as of `spec` (a commit, tag, branch or `HEAD~n`).
pub fn run(
    ws: &Workspace,
    request: &Request,
    spec: &str,
    inner: &Verb,
    now: i64,
) -> Result<Output> {
    let comparison = matches!(inner, Verb::Plan(crate::plan::PlanVerb::Compare(_)));
    let (commit, scratch, unreadable) = files(ws, spec, comparison)?;
    let short: String = commit.as_str().chars().take(12).collect();
    let at_ws = Workspace {
        made: ws.made.clone(),
        root: scratch.root.clone(),
        repo: None,
        seat: crate::workspace::seat::Seat::default(),
        hook: ws.hook,
        look: crate::workspace::look::SharedLook::default(),
        secret_bypass: ws.secret_bypass,
    };
    let mut session = Session::open(&at_ws, None, false, now)?;
    // The scratch walk sees regular files only. Index the links as unreadable
    // so scans count them without giving their target text to any reader.
    if !unreadable.is_empty() {
        let tx = session.conn.transaction()?;
        for input in unreadable {
            build::insert_file(&tx, input)?;
        }
        derive::phase_b(&tx)?;
        tx.commit()?;
    }
    session.pin = pin(commit.as_str());
    session.index = IndexState::At;
    session.at = Some(short.clone());
    session.origin = ws
        .repo
        .clone()
        .map(|repo| (repo, commit.as_str().to_owned()));
    let cwd = match request.cwd.strip_prefix(&ws.root) {
        Ok(inside) => scratch.root.join(inside),
        Err(_) => request.cwd.clone(),
    };
    let asked = Request {
        verb: inner.clone(),
        cwd,
        ..request.clone()
    };
    let (mut answer, name, mut args) = match inner {
        Verb::Plan(crate::plan::PlanVerb::Compare(q)) => {
            crate::plan::comparison::answer(&session, q, &scratch.nonregular)?
        }
        _ => crate::answer(&session, &asked)?,
    };
    answer.notes.push(format!(
        "as of {short}: answered from that commit's KB files; no citation verdict is shown \
         (none was judged at {short}); `writfold kb stale` checks today's"
    ));
    args.push(format!("at={}", commit.as_str()));
    let frame = Frame {
        verb: name.to_owned(),
        args,
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    };
    session.emit(&answer, &frame)
}

/// The commit `spec` names, its regular files and its unreadable KB inputs.
fn files(
    ws: &Workspace,
    spec: &str,
    comparison: bool,
) -> Result<(GitObjectId, Scratch, Vec<build::Input>)> {
    let Some(repo) = &ws.repo else {
        return Err(KbError::Refused(
            "--at needs a KB under Git; this one is not".into(),
        ));
    };
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let Some(commit) = kb_commit(&git, repo.reads(), spec, budgets()?, &CANCELLED)? else {
        return Err(KbError::Refused(format!(
            "--at {spec} names no commit in this repository (a shallow clone may not hold it)"
        )));
    };
    let (tree, links) =
        pinned_tree_and_links(&git, &repo.git_dir, &commit, budgets()?, &CANCELLED)?;
    let mut regular = Vec::new();
    let mut unreadable = Vec::new();
    let mut nonregular: Vec<_> = links
        .iter()
        .filter_map(|path| path.strip_prefix(repo.prefix.as_str()))
        .map(str::to_owned)
        .collect();
    let mut has_assets = false;
    for entry in tree {
        let Some(path) = entry
            .path
            .strip_prefix(repo.prefix.as_str())
            .filter(|p| safe(p))
        else {
            continue;
        };
        has_assets |= path.starts_with("inventory/assets/");
        if entry.is_regular() {
            regular.push((path.to_owned(), entry.blob));
        } else {
            nonregular.push(path.to_owned());
            let Some(kind) = classify(path) else { continue };
            unreadable.push(build::Input {
                path: path.to_owned(),
                kind,
                bytes: Err("not a regular file in the Git tree".into()),
            });
        }
    }
    if !has_assets {
        let short: String = commit.as_str().chars().take(12).collect();
        return Err(KbError::Refused(format!(
            "the KB at {} holds no inventory/assets/ at {short}: it did not exist there",
            ws.root.display()
        )));
    }
    let ids: Vec<GitObjectId> = regular.iter().map(|(_, id)| id.clone()).collect();
    let bytes = pinned_blobs(&git, &repo.git_dir, &ids, budgets()?, &CANCELLED)?;
    let scratch = Scratch::create(nonregular)?;
    if comparison {
        scratch.check_names()?;
    }
    for ((path, _), content) in regular.iter().zip(bytes) {
        scratch.write(path, &content)?;
    }
    Ok((commit, scratch, unreadable))
}

/// The pin of an answer as of `commit`: labelled by the commit, with a
/// digest no live snapshot has, so a cursor never crosses between them.
fn pin(commit: &str) -> Pin {
    let material = pin_material(&format!("at {commit}"), &[]);
    Pin {
        head: Some(commit.to_owned()),
        dirty: 0,
        digest: hex(&Sha256::digest(material.as_bytes())),
    }
}

/// A relative path whose every part is a plain name (Git refuses others
/// in a tree; a damaged one is skipped rather than written outside).
fn safe(path: &str) -> bool {
    !path.is_empty()
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// The scratch copy of the KB's files, removed on drop.
struct Scratch {
    root: PathBuf,
    // Unindexed plan events must not vanish silently from a historical fold.
    nonregular: Vec<String>,
}

impl Scratch {
    fn create(nonregular: Vec<String>) -> Result<Self> {
        Self::create_in(&std::env::temp_dir(), nonregular)
    }

    fn create_in(base: &Path, nonregular: Vec<String>) -> Result<Self> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let root = base.join(format!("writfold-at-{}-{nanos}", std::process::id()));
        std::fs::create_dir(&root)?;
        Ok(Self { root, nonregular })
    }

    /// A missing receipt must not resolve to a differently cased Git path
    /// on a case-folding temporary filesystem (e.g. a WSL Windows mount).
    fn check_names(&self) -> Result<()> {
        let probe = self.root.join("Case");
        std::fs::create_dir(&probe)?;
        if self.root.join("case").try_exists()? {
            return Err(KbError::Refused(
                "plan compare needs a case-sensitive temporary directory; set TMPDIR and retry"
                    .into(),
            ));
        }
        std::fs::remove_dir(probe)?;
        Ok(())
    }

    fn write(&self, path: &str, content: &[u8]) -> Result<()> {
        use std::io::Write;
        let file = self.root.join(Path::new(path));
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::File::create_new(file)?.write_all(content)?;
        Ok(())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort removal of a scratch copy in the temporary directory"
        )]
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[cfg(test)]
mod scratch_tests;
