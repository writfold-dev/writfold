//! Core fetch -> merge -> secret-check -> push loop for `kb sync` (#1778).
use super::held::discover_remote_held;
use super::report::{
    HeldFallback, StopRecord, finish_ok, git_busy_marker, is_timeout, previous_remote_tip,
    record_hold, resolve_timeout, save_stop, stop_with_held,
};
use super::secret::check_push;
use super::{Outcome, SyncOptions, SyncStep};
use crate::error::Result;
use crate::workspace::sync_state::{HeldBranch, SyncState, clone_id};
use crate::workspace::{Repo, Workspace};
use crate::write::atomic::Lock as WriteLock;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use writfold_runtime::git::{
    GitExecutable, MergeOutcome, PushOutcome, SyncRepo, SyncUpstream, kb_sync_diff_files,
    kb_sync_fetch, kb_sync_is_ancestor, kb_sync_merge, kb_sync_push, kb_sync_rev_list,
    kb_sync_rev_parse, kb_sync_upstream,
};

const MAX_TRIES: u32 = 3;
const WRITE_LOCK_WAIT: Duration = Duration::from_secs(30);

struct Ctx<'a> {
    ws: &'a Workspace,
    state_dir: &'a Path,
    git: &'a GitExecutable<'a>,
    repo: SyncRepo<'a>,
    upstream: &'a SyncUpstream,
    cid: String,
    prev: Option<SyncState>,
    opts: &'a SyncOptions,
    now: i64,
    cancelled: AtomicBool,
}

enum Step {
    Continue,
    Done(usize, Option<String>),
    Stop(Box<Outcome>),
}

pub(super) fn run_locked(
    ws: &Workspace,
    repo: &Repo,
    state_dir: &Path,
    git: &GitExecutable<'_>,
    opts: &SyncOptions,
    now: i64,
) -> Result<Outcome> {
    let prev = SyncState::load_from(state_dir);
    let stop = |status, detail| {
        save_stop(StopRecord {
            state_dir,
            prev: prev.as_ref(),
            status,
            detail: Some(detail),
            unpushed: 0,
            held_branch: None,
            held_status: None,
            remote_held: Vec::new(),
            now,
        })
    };
    if let Some(why) = git_busy_marker(repo) {
        return stop("stopped:busy", why.into());
    }
    let Some(branch) = crate::write::commit::note::branch(repo) else {
        return stop("stopped:detached", "HEAD is detached".into());
    };
    let sync_repo = SyncRepo {
        git_dir: &repo.git_dir,
        work_tree: &repo.work_tree,
        timeout: resolve_timeout(opts.timeout),
    };
    let cancelled = AtomicBool::new(false);
    let Some(upstream) = kb_sync_upstream(git, sync_repo, &branch, &cancelled)? else {
        return stop(
            "unknown",
            format!("branch {branch} has no upstream configured"),
        );
    };
    if opts.automatic
        && let Err(why) = super::consent::verify_automatic_target(&upstream)
    {
        return stop("stopped:address", why);
    }
    let ctx = Ctx {
        ws,
        state_dir,
        git,
        repo: sync_repo,
        upstream: &upstream,
        cid: clone_id(state_dir)?,
        prev,
        opts,
        now,
        cancelled,
    };
    ctx.run()
}

impl Ctx<'_> {
    fn run(&self) -> Result<Outcome> {
        let mut total_pulled = 0usize;
        let mut total_pushed = 0usize;
        let mut remote_tip = None;
        let mut policy_changed = Vec::new();
        let mut remote_held = Vec::new();
        for attempt in 0..MAX_TRIES {
            match self.one_attempt(
                attempt,
                &mut total_pulled,
                &mut policy_changed,
                &mut remote_held,
            )? {
                Step::Continue => continue,
                Step::Done(pushed, tip) => {
                    total_pushed = pushed;
                    remote_tip = tip;
                    break;
                }
                Step::Stop(outcome) => return Ok(*outcome),
            }
        }
        let fb = self.fallback("");
        finish_ok(
            &fb,
            total_pulled,
            total_pushed,
            remote_tip,
            policy_changed,
            remote_held,
        )
    }

    fn one_attempt(
        &self,
        attempt: u32,
        total_pulled: &mut usize,
        policy_changed: &mut Vec<String>,
        remote_held: &mut Vec<HeldBranch>,
    ) -> Result<Step> {
        let old_tip = previous_remote_tip(
            self.prev.as_ref(),
            self.git,
            self.repo,
            self.upstream,
            &self.cancelled,
        );
        if let Err(err) = kb_sync_fetch(self.git, self.repo, &self.upstream.remote, &self.cancelled)
        {
            let unpushed = self.count_unpushed(&self.upstream.tracking_ref);
            let status = if is_timeout(&err) {
                "failed:timeout"
            } else {
                "failed:network"
            };
            return Ok(Step::Stop(Box::new(self.stop(
                status,
                Some(err.to_string()),
                unpushed,
                remote_held.clone(),
            )?)));
        }
        (self.opts.probe)(SyncStep::AfterFetch);
        let tracking = kb_sync_rev_parse(
            self.git,
            self.repo,
            &self.upstream.tracking_ref,
            &self.cancelled,
        )?;
        if let Some(ref tip) = tracking {
            *remote_held =
                discover_remote_held(self.git, self.repo, self.upstream, tip, &self.cancelled)?;
            if let Some(outcome) = self.check_rewound(old_tip.as_deref(), tip, remote_held)? {
                return Ok(Step::Stop(Box::new(outcome)));
            }
            if let Some(outcome) =
                self.merge_incoming(tip, total_pulled, policy_changed, remote_held)?
            {
                return Ok(Step::Stop(Box::new(outcome)));
            }
        }
        self.push_outgoing(attempt, tracking.as_deref(), remote_held)
    }

    fn check_rewound(
        &self,
        old_tip: Option<&str>,
        new_tip: &str,
        remote_held: &[HeldBranch],
    ) -> Result<Option<Outcome>> {
        if !self.opts.automatic {
            return Ok(None);
        }
        let Some(old) = old_tip else {
            return Ok(None);
        };
        if kb_sync_is_ancestor(self.git, self.repo, old, new_tip, &self.cancelled).unwrap_or(true) {
            return Ok(None);
        }
        let unpushed = self.count_unpushed(&self.upstream.tracking_ref);
        Ok(Some(self.stop(
            "stopped:rewound",
            Some("remote tip does not contain the previously seen commit".into()),
            unpushed,
            remote_held.to_vec(),
        )?))
    }

    fn merge_incoming(
        &self,
        tip: &str,
        total_pulled: &mut usize,
        policy_changed: &mut Vec<String>,
        remote_held: &[HeldBranch],
    ) -> Result<Option<Outcome>> {
        let incoming = kb_sync_rev_list(
            self.git,
            self.repo,
            &format!("HEAD..{tip}"),
            &self.cancelled,
        )?;
        if incoming.is_empty() {
            return Ok(None);
        }
        let dot_wf: Vec<String> =
            kb_sync_diff_files(self.git, self.repo, "HEAD", tip, &self.cancelled)?
                .into_iter()
                .filter(|p| p.starts_with(".writfold/"))
                .collect();
        if self.opts.automatic && !dot_wf.is_empty() {
            let detail = format!(
                "{} commit(s) change .writfold/ ({}); next: writfold kb sync",
                incoming.len(),
                dot_wf.join(", ")
            );
            return Ok(Some(self.fallback_held(
                tip,
                "stopped:policy",
                detail,
                remote_held,
            )?));
        }
        for p in dot_wf {
            if !policy_changed.contains(&p) {
                policy_changed.push(p);
            }
        }
        (self.opts.probe)(SyncStep::BeforeMerge);
        let write_lock = WriteLock::within(self.state_dir, WRITE_LOCK_WAIT)?;
        let merged = kb_sync_merge(self.git, self.repo, tip, &self.cancelled)?;
        drop(write_lock);
        match merged {
            MergeOutcome::Clean => {
                *total_pulled += incoming.len();
                (self.opts.probe)(SyncStep::AfterMerge);
                Ok(None)
            }
            MergeOutcome::Conflict(paths) => {
                let detail = if paths.is_empty() {
                    "merge conflict (aborted)".into()
                } else {
                    paths.join(", ")
                };
                Ok(Some(self.fallback_held(
                    tip,
                    "stopped:conflict",
                    detail,
                    remote_held,
                )?))
            }
            MergeOutcome::DirtyTree(msg) => Ok(Some(self.fallback_held(
                tip,
                "stopped:dirty",
                msg.trim().to_owned(),
                remote_held,
            )?)),
        }
    }

    fn push_outgoing(
        &self,
        attempt: u32,
        tracking: Option<&str>,
        remote_held: &[HeldBranch],
    ) -> Result<Step> {
        let Some(tip) = kb_sync_rev_parse(self.git, self.repo, "HEAD", &self.cancelled)? else {
            return Ok(Step::Done(0, tracking.map(str::to_owned)));
        };
        let range = tracking.map_or_else(|| tip.clone(), |base| format!("{base}..{tip}"));
        let outgoing = kb_sync_rev_list(self.git, self.repo, &range, &self.cancelled)?;
        if outgoing.is_empty() {
            return Ok(Step::Done(0, tracking.map(str::to_owned).or(Some(tip))));
        }
        if let Some(reason) = check_push(
            self.git,
            self.repo,
            &self.ws.root,
            tracking,
            self.opts.publish.as_deref(),
            &self.cancelled,
        )? {
            let outcome = record_hold(
                self.state_dir,
                self.prev.as_ref(),
                reason,
                outgoing.len(),
                remote_held.to_vec(),
                self.now,
            )?;
            return Ok(Step::Stop(Box::new(outcome)));
        }
        (self.opts.probe)(SyncStep::BeforePush);
        let refspec = format!("{tip}:refs/heads/{}", self.upstream.remote_branch);
        match kb_sync_push(
            self.git,
            self.repo,
            &self.upstream.remote,
            &refspec,
            &self.cancelled,
        ) {
            PushOutcome::Ok => Ok(Step::Done(outgoing.len(), Some(tip))),
            PushOutcome::Rejected(_) if attempt + 1 < MAX_TRIES => Ok(Step::Continue),
            PushOutcome::Rejected(why) => {
                let msg = format!("push rejected after {MAX_TRIES} tries: {}", why.trim());
                Ok(Step::Stop(Box::new(self.stop(
                    "failed:rejected",
                    Some(msg),
                    outgoing.len(),
                    remote_held.to_vec(),
                )?)))
            }
            PushOutcome::Timeout => Ok(Step::Stop(Box::new(self.stop(
                "failed:timeout",
                Some("git push timed out".into()),
                outgoing.len(),
                remote_held.to_vec(),
            )?))),
            PushOutcome::Failed(why) => Ok(Step::Stop(Box::new(self.stop(
                "failed:network",
                Some(why.trim().to_owned()),
                outgoing.len(),
                remote_held.to_vec(),
            )?))),
        }
    }

    fn fallback<'b>(&'b self, tip: &'b str) -> HeldFallback<'b> {
        HeldFallback {
            ws: self.ws,
            state_dir: self.state_dir,
            git: self.git,
            repo: self.repo,
            upstream: self.upstream,
            cid: &self.cid,
            tip,
            prev: self.prev.as_ref(),
            publish: self.opts.publish.as_deref(),
            cancelled: &self.cancelled,
            now: self.now,
        }
    }

    fn fallback_held(
        &self,
        tip: &str,
        status: &str,
        detail: String,
        remote_held: &[HeldBranch],
    ) -> Result<Outcome> {
        let unpushed = self.count_unpushed(tip);
        let fb = self.fallback(tip);
        stop_with_held(&fb, status, detail, unpushed, remote_held.to_vec())
    }

    fn stop(
        &self,
        status: &str,
        detail: Option<String>,
        unpushed: usize,
        remote_held: Vec<HeldBranch>,
    ) -> Result<Outcome> {
        save_stop(StopRecord {
            state_dir: self.state_dir,
            prev: self.prev.as_ref(),
            status,
            detail,
            unpushed,
            held_branch: None,
            held_status: None,
            remote_held,
            now: self.now,
        })
    }

    fn count_unpushed(&self, tracking: &str) -> usize {
        kb_sync_rev_list(
            self.git,
            self.repo,
            &format!("{tracking}..HEAD"),
            &self.cancelled,
        )
        .map(|v| v.len())
        .unwrap_or(0)
    }
}
