//! `writfold kb sync [--quiet] [--publish COMMIT] [--allow-push]` (#1778, #1779):
//! fetch, merge (never rebase), secret-check, and push (never forced).
pub mod child;
pub mod consent;
pub mod held;
pub mod lock;
mod report;
mod run;
pub mod secret;

use crate::emit::Answers as _;
use crate::emit::{Answer, Frame, Output, Row};
use crate::error::{KbError, Result};
use crate::place::Place;
use crate::session::Session;
use crate::workspace::sync_state::HeldBranch;
use crate::workspace::{GitTool, Workspace};
use lock::SyncLock;
use std::time::Duration;

/// Probe points for fault-injection tests (#1778).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncStep {
    AfterFetch,
    BeforeMerge,
    AfterMerge,
    BeforePush,
}

pub type SyncProbe = fn(SyncStep);

pub fn no_sync_probe(_: SyncStep) {}

/// Options for a sync run.
#[derive(Clone, Debug)]
pub struct SyncOptions {
    pub quiet: bool,
    /// True when started by a verb or hook (stops on `.writfold/` changes and
    /// remote rewinds). False when typed directly by the operator (`kb sync`).
    pub automatic: bool,
    /// Optional commit prefix approved by operator `--publish COMMIT`.
    pub publish: Option<String>,
    /// Override hard network timeout (defaults to 30s or `WRITFOLD_SYNC_TIMEOUT_MS`).
    pub timeout: Option<Duration>,
    /// Override quiet window for `--child` (defaults to 5s or `WRITFOLD_SYNC_WINDOW_MS`).
    pub window: Option<Duration>,
    pub probe: SyncProbe,
    /// Operator consent (`writfold kb sync --allow-push`, #1779).
    pub allow_push: bool,
    /// Internal detached auto-sync child (`writfold kb sync --child`, #1779).
    pub child: bool,
}

impl Default for SyncOptions {
    fn default() -> Self {
        Self {
            quiet: false,
            automatic: false,
            publish: None,
            timeout: None,
            window: None,
            probe: no_sync_probe,
            allow_push: false,
            child: false,
        }
    }
}

/// Outcome of one `sync` attempt, rendered by [`execute`].
pub(super) struct Outcome {
    pub status: String,
    pub pulled: usize,
    pub pushed: usize,
    pub upstream_label: Option<String>,
    pub policy_changed: Vec<String>,
    pub remote_held: Vec<HeldBranch>,
    pub notes: Vec<String>,
    pub flagged: bool,
}

/// Execute `writfold kb sync`.
pub fn execute(ws: &Workspace, request: &Place, opts: &SyncOptions, now: i64) -> Result<Output> {
    if opts.allow_push {
        return consent::allow_push(ws, request, now);
    }
    if opts.child {
        child::run_child_with_probe(ws, opts, now, child::no_child_probe)?;
        return Ok(Output {
            text: String::new(),
            exit: 0,
            report: None,
            shown: None,
            drawn: None,
        });
    }
    let Some(repo) = &ws.repo else {
        return Err(KbError::Refused("sync needs a KB under Git".into()));
    };
    if !crate::migrate::is_kb_own_repo(ws) {
        return Err(KbError::Refused(
            "sync is refused in a repository that holds code as well: the branch is a person's"
                .into(),
        ));
    }
    let state_dir = repo.git_dir.join("writfold");
    let Some(_sync_lock) = SyncLock::try_acquire(&state_dir)? else {
        return emit_busy(ws, request, now);
    };
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let outcome = run::run_locked(ws, repo, &state_dir, &git, opts, now)?;
    emit_outcome(ws, &tool, request, opts.quiet, outcome, now)
}

fn emit_busy(ws: &Workspace, request: &Place, now: i64) -> Result<Output> {
    let tool = GitTool::locate()?;
    let session = Session::open(ws, Some(&tool), false, now)?;
    let answer = Answer {
        notes: vec!["another sync is already running; nothing done".into()],
        words: vec![("sync", "busy".into())],
        ..Answer::default()
    };
    let frame = Frame {
        verb: "sync".into(),
        args: Vec::new(),
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    };
    session.emit(&answer, &frame)
}

fn emit_outcome(
    ws: &Workspace,
    tool: &GitTool,
    request: &Place,
    quiet: bool,
    outcome: Outcome,
    now: i64,
) -> Result<Output> {
    let session = Session::open(ws, Some(tool), false, now)?;
    let mut answer = Answer {
        flagged: outcome.flagged,
        notes: outcome.notes,
        ..Answer::default()
    };
    if !quiet {
        let text = match (outcome.status.as_str(), &outcome.upstream_label) {
            ("ok", Some(up)) => format!(
                "sync complete: pulled {} commits, pushed {} to {up}",
                outcome.pulled, outcome.pushed
            ),
            (other, _) => format!("sync {other}"),
        };
        answer.rows.push(Row {
            kind: "sync",
            id: outcome.upstream_label.unwrap_or_else(|| "kb".into()),
            status: Some(outcome.status.clone()),
            text,
            ..Row::default()
        });
        for held in &outcome.remote_held {
            if held.commits > 0 {
                let runs = if held.runs.is_empty() {
                    String::new()
                } else {
                    format!(" (runs: {})", held.runs.join(", "))
                };
                answer.rows.push(Row {
                    kind: "held",
                    id: held.branch.clone(),
                    status: Some("unmerged".into()),
                    text: format!("{} commit(s) not on main{runs}", held.commits),
                    ..Row::default()
                });
            }
        }
    }
    if !outcome.policy_changed.is_empty() {
        answer.notes.push(format!(
            "policy changed: {}",
            outcome.policy_changed.join(", ")
        ));
    }
    answer.counts.push(("pulled", outcome.pulled));
    answer.counts.push(("pushed", outcome.pushed));
    if outcome.status == "ok" {
        answer.words.push(("sync", "ok".into()));
    }
    let frame = Frame {
        verb: "sync".into(),
        args: Vec::new(),
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    };
    session.emit(&answer, &frame)
}
