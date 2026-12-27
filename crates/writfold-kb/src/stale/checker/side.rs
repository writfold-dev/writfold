//! The checkers of one `kb stale`, side by side (#1222): at most
//! [`spawn::AT_ONCE`] processes at a time, started in the order of their
//! kinds, each within its own deadline and all within one bound. Kinds that
//! name the same checker take turns: one checker never runs twice at once. A checker
//! that the bound leaves no time for is not started, and one it cuts short
//! fails like any timeout, so no token of either is ever fresh.
use super::{Exchange, spawn, speak};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use writfold_core::verdict::Handshake;

/// One kind to ask its checker about.
pub(super) struct Job<'a> {
    pub kind: &'a str,
    pub name: &'a str,
    pub requests: Vec<(String, Value)>,
    /// The sandbox it starts in; none with no sandbox.
    pub boxed: Option<super::held::Boxed>,
}

/// The limits of one run of the checkers.
#[derive(Clone, Copy)]
pub(super) struct Bounds {
    pub each: u64,
    pub total: u64,
    pub at_once: usize,
}

impl Bounds {
    pub(super) fn from_env() -> Self {
        Self {
            each: spawn::timeout(),
            total: spawn::total_timeout(),
            at_once: spawn::at_once(),
        }
    }
}

/// How the exchange with one checker ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Ended {
    Answered,
    Timeout,
    Failed,
    Absent,
}

/// Which checker was asked about what, how long it took and how it ended.
#[derive(Clone, Debug)]
pub struct Asked {
    pub kind: String,
    pub checker: String,
    pub tokens: usize,
    pub took: Duration,
    pub ended: Ended,
}

impl fmt::Display for Asked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ended = match self.ended {
            Ended::Answered => "answered",
            Ended::Timeout => "timeout",
            Ended::Failed => "failed",
            Ended::Absent => "absent",
        };
        write!(
            f,
            "checker {} (kind {}): {} token{} asked, {:.1} s, {ended}",
            self.checker,
            self.kind,
            self.tokens,
            if self.tokens == 1 { "" } else { "s" },
            self.took.as_secs_f64()
        )
    }
}

/// What one job came to. `exchange` is `None` when the checker is not on
/// `PATH`.
pub(super) struct Done {
    pub exchange: Option<Exchange>,
    took: Duration,
}

impl Done {
    pub(super) fn asked(&self, job: &Job<'_>) -> Asked {
        let ended = match &self.exchange {
            None => Ended::Absent,
            Some(x) if x.timed_out => Ended::Timeout,
            Some(x) if x.refused(job.kind, "check").is_some() => Ended::Failed,
            Some(_) => Ended::Answered,
        };
        Asked {
            kind: job.kind.to_owned(),
            checker: job.name.to_owned(),
            tokens: job.requests.len(),
            took: self.took,
            ended,
        }
    }
}

/// Run every job; the results are in the jobs' order.
pub(super) fn all(root: &Path, jobs: &[Job<'_>], bounds: Bounds) -> Vec<Done> {
    let started = Instant::now();
    let turns = turns(jobs);
    let next = AtomicUsize::new(0);
    let worker = || {
        let mut done = Vec::new();
        loop {
            let Some(turn) = turns.get(next.fetch_add(1, Ordering::Relaxed)) else {
                return done;
            };
            for &(index, job) in turn {
                done.push((index, one(root, job, bounds, started)));
            }
        }
    };
    let mut done: Vec<(usize, Done)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..bounds.at_once.min(turns.len()))
            .map(|_| scope.spawn(worker))
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });
    done.sort_by_key(|(index, _)| *index);
    done.into_iter().map(|(_, done)| done).collect()
}

/// The jobs by checker, in the order of each checker's first kind.
fn turns<'a, 'j>(jobs: &'a [Job<'j>]) -> Vec<Vec<(usize, &'a Job<'j>)>> {
    let mut turns: Vec<Vec<(usize, &Job<'_>)>> = Vec::new();
    for (index, job) in jobs.iter().enumerate() {
        match turns
            .iter_mut()
            .find(|turn| turn.iter().any(|(_, other)| other.name == job.name))
        {
            Some(turn) => turn.push((index, job)),
            None => turns.push(vec![(index, job)]),
        }
    }
    turns
}

fn one(root: &Path, job: &Job<'_>, bounds: Bounds, started: Instant) -> Done {
    let Some(program) = spawn::find(job.name) else {
        return Done {
            exchange: None,
            took: Duration::ZERO,
        };
    };
    let left = Duration::from_secs(bounds.total).saturating_sub(started.elapsed());
    let own = Duration::from_secs(bounds.each);
    let ran_out = format!("timed out: the {} s for all checkers ran out", bounds.total);
    if left.is_zero() {
        return Done {
            exchange: Some(Exchange {
                description: None,
                handshake: Handshake::Protocol,
                failed: Some(ran_out),
                replies: BTreeMap::new(),
                timed_out: true,
            }),
            took: Duration::ZERO,
        };
    }
    let deadline = if own <= left {
        spawn::Deadline {
            limit: own,
            said: format!("timed out after {} s", bounds.each),
        }
    } else {
        spawn::Deadline {
            limit: left,
            said: ran_out,
        }
    };
    let asked = Instant::now();
    let at = (root, job.boxed.as_ref());
    let exchange = speak(&program, at, job.kind, "check", &job.requests, &deadline);
    Done {
        exchange: Some(exchange),
        took: asked.elapsed(),
    }
}
