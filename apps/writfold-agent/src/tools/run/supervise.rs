//! One command run to its end, or stopped at its bound or by the operator.
//! The call returns then, whatever its processes do (#1206).
use super::{group, keep};
use crate::tools::retain::Retained;
use rustix::process::Pid;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use writfold_harness::claim::Claimed;
use writfold_harness::id::CallId;

/// How one contained process ended.
pub(super) enum Ended {
    Exited(Option<i32>),
    TimedOut,
    /// The operator stopped it (#529).
    Cancelled,
    NotStarted(String),
}

/// How often rows reach the view while a command runs.
const ROWS_EVERY: Duration = Duration::from_millis(100);

/// How long a killed group's pipes take to end.
const SETTLE: Duration = Duration::from_millis(500);

/// The rows on their way to the view: whole ones, at most one batch each
/// [`ROWS_EVERY`].
struct View<'a> {
    seen: Receiver<Vec<u8>>,
    batch: Vec<u8>,
    shown_at: Instant,
    progress: &'a mut dyn FnMut(&str),
}

impl View<'_> {
    fn turn(&mut self) {
        while let Ok(rows) = self.seen.try_recv() {
            self.batch.extend_from_slice(&rows);
        }
        if self.shown_at.elapsed() >= ROWS_EVERY {
            self.flush(false);
            self.shown_at = Instant::now();
        }
    }

    /// What follows the last line end waits for the rest of its row, or for
    /// the end.
    fn flush(&mut self, last: bool) {
        let rows = if last {
            self.batch.len()
        } else {
            let end = self.batch.iter().rposition(|byte| *byte == b'\n');
            end.map_or(0, |at| at.saturating_add(1))
        };
        if rows > 0 {
            let rows: Vec<u8> = self.batch.drain(..rows).collect();
            (self.progress)(&String::from_utf8_lossy(&rows));
        }
    }

    /// Whether every stream of `streams` ends within `patience`.
    fn ends(&mut self, streams: &[(&str, keep::Reading)], patience: Duration) -> bool {
        let since = Instant::now();
        loop {
            self.turn();
            if streams.iter().all(|(_, reading)| reading.ended()) {
                return true;
            }
            if since.elapsed() >= patience {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// The pipe behind `end`, as `/proc` names it.
fn pipe(end: &impl AsRawFd) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/self/fd/{}", end.as_raw_fd())).ok()
}

/// Run the command; stop it and its descendants at `timeout` or when the
/// operator stops it. Output reaches `progress` as it is produced,
/// coalesced: a view of the work, never the evidence. Output past what is
/// shown is retained as `kept_as`'s result.
pub(super) fn supervise(
    claimed: &Claimed,
    cmd: std::process::Command,
    (timeout, stop): (Duration, &Arc<AtomicBool>),
    kept_as: Option<(&Retained, CallId)>,
    progress: &mut dyn FnMut(&str),
) -> (Ended, String) {
    if let Err(why) = claimed.of(writfold_harness::wants::Act::Run) {
        return (Ended::NotStarted(why), String::new());
    }
    let mut child = match group::watched(&cmd).spawn() {
        Ok(child) => child,
        Err(why) => return (Ended::NotStarted(why.to_string()), String::new()),
    };
    let leader = Pid::from_child(&child);
    let hold = child.stdin.take();
    let mut pipes = Vec::new();
    pipes.extend(child.stdout.as_ref().and_then(pipe));
    pipes.extend(child.stderr.as_ref().and_then(pipe));
    let (rows, seen) = std::sync::mpsc::sync_channel(64);
    let out = (child.stdout.take()).map(|s| ("", keep::drain(s, rows.clone())));
    let err = (child.stderr.take()).map(|s| ("stderr:\n", keep::drain(s, rows)));
    let streams: Vec<(&str, keep::Reading)> = [out, err].into_iter().flatten().collect();
    let mut view = View {
        seen,
        batch: Vec::new(),
        shown_at: Instant::now(),
        progress,
    };
    let start = Instant::now();
    let stopped = loop {
        view.turn();
        if group::over(leader) {
            break None;
        }
        if stop.load(Ordering::SeqCst) {
            break Some(Ended::Cancelled);
        }
        if start.elapsed() >= timeout {
            break Some(Ended::TimedOut);
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    // A command that ended of itself may have left something that still
    // writes; a stopped one is killed first.
    if stopped.is_none() {
        view.ends(&streams, group::PATIENCE);
    }
    group::kill(leader);
    let grace = stopped.as_ref().map_or(SETTLE, |_| group::PATIENCE);
    let whole = view.ends(&streams, grace);
    drop(hold);
    let ended = match child.wait() {
        Ok(status) => stopped.unwrap_or(Ended::Exited(status.code())),
        Err(why) => Ended::NotStarted(why.to_string()),
    };
    let read: Vec<(&str, keep::Drained)> = (streams.iter())
        .map(|(name, reading)| (*name, reading.take()))
        .collect();
    view.turn();
    view.flush(true);
    let mut text = shown(&read, kept_as);
    if !whole {
        text.push_str(&missing(&group::holders(&pipes), leader));
    }
    (ended, text)
}

/// What is said of output that was not read to its end.
fn missing(holders: &[u32], leader: Pid) -> String {
    let who = if holders.is_empty() {
        format!("of process group {}", leader.as_raw_nonzero())
    } else {
        let ids: Vec<String> = holders.iter().map(u32::to_string).collect();
        ids.join(", ")
    };
    format!(
        "\n[output may be missing: the pipes stayed open after the command was stopped; a process may still be running: {who}]\n"
    )
}

/// The streams as the model sees them: the first and last of each, cut at
/// line boundaries. If anything was cut, the whole of what was drained is
/// kept as the call's result and the text says where; without a place to
/// keep it, it only counts what is gone.
fn shown(streams: &[(&str, keep::Drained)], kept_as: Option<(&Retained, CallId)>) -> String {
    let (mut text, mut whole) = (String::new(), Vec::new());
    let (mut hidden, mut lost) = (0_usize, 0_usize);
    for (name, drained) in streams {
        if drained.total == 0 {
            continue;
        }
        let (part, left) = drained.shown();
        text.push_str(name);
        text.push_str(&part);
        whole.extend_from_slice(name.as_bytes());
        whole.extend_from_slice(&drained.first);
        hidden = hidden.saturating_add(left);
        lost = lost.saturating_add(drained.total.saturating_sub(drained.first.len()));
    }
    if hidden == 0 {
        return text;
    }
    let call = kept_as.and_then(|(store, call)| store.keep(call, &whole).then_some(call));
    match call {
        Some(call) => {
            text.push_str(&format!(
                "\n[{hidden} bytes not shown; retained as result:{id}",
                id = call.0
            ));
            if lost > 0 {
                text.push_str(&format!(
                    "; {lost} bytes past the retained limit were not kept"
                ));
            }
            text.push_str(&format!("]\nnext: read result:{}\n", call.0));
        }
        None => text.push_str(&format!("\n[{hidden} bytes not kept]\n")),
    }
    text
}
