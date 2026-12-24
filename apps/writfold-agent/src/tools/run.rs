//! `run COMMAND` with optional `{"write": bool, "network": bool,
//! "timeout_s": n}` (#456): one shell command in the work tree, contained.
//!
//! The proved `native::run::admit` decides whether it may start: never for
//! a read-only worker, only with `shell` granted, write and network only
//! when asked for and held, and never uncontained under the default policy
//! (an uncontained mode is the owner's open question; it stays refused).
//! What the command changed is observed before and after and attributed by
//! the proved `native::run::attribute`; a change the call had no right to
//! make is a violation. A command's exit is never a receipt
//! (`native::run::credits`): gates run with `kb gate run`, which Core
//! records. A command that outlives its time is stopped with every
//! descendant and returns an error, never nothing.
pub(crate) mod args;
mod barred;
mod blame;
mod bytes;
pub mod folders;
mod inventory;
mod keep;
mod said;
pub(crate) mod sandbox;
pub mod stops;
mod unknown;

use super::retain::Retained;
use super::{failed, landed};
use crate::seen::Seen;
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};
use writfold_core::guard::Fact;
use writfold_core::native::grants::Grants;
use writfold_core::native::run::{
    Admission, Approved, Attribution, Landed, Reach, Worker, admit, attribute, could,
};
use writfold_harness::did::Did;
use writfold_harness::id::CallId;
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, Receipt, Rights, Status, Tool};

pub struct Run {
    pub tree: PathBuf,
    /// Where each child works (#526).
    pub trees: crate::trees::Trees,
    pub kb: PathBuf,
    /// What the engine gave each call that is about to run: its agent's own
    /// grants (#1202). A call that was given none does not run.
    pub given: std::sync::Mutex<std::collections::BTreeMap<u64, Rights>>,
    pub seen: Seen,
    /// Where output a call cut is kept, to be read as `result:<call>`.
    pub retained: Retained,
    /// Stop flags of the commands now running (#529).
    /// Shared, so the edge's supervisor thread can hold a handle while the
    /// driver's thread is blocked in `run`.
    pub stops: Arc<stops::Stops>,
    /// The tree as the last command left it (#536).
    pub known: inventory::Known,
    /// Toolchains under home, bound read-only (#548).
    pub roots: crate::roots::Shared,
    /// Calls the operator's approval cleared (the engine's dispatch of a
    /// call above standing): each is spent by the run it clears.
    pub approvals: std::sync::Mutex<std::collections::BTreeSet<u64>>,
    /// The session's ID, exported to every command as `WRITFOLD_SESSION`, so
    /// a Git hook it starts is never unnamed (`sites.whole`, #745).
    pub session: String,
}

impl Run {
    /// What the proved admission gives this call: write, network, and
    /// whether it runs open; else why it does not run.
    fn admitted(&self, call: &Call, want: &args::Asked) -> Result<(bool, bool, bool), String> {
        let contained = if sandbox::available() {
            Fact::Met
        } else {
            Fact::Unmet
        };
        let rights = self.given.lock().ok();
        let Some(Rights { held, answered }) = rights.and_then(|mut given| given.remove(&call.id.0))
        else {
            return Err("error: not run: no rights were given for this call".into());
        };
        if needs_why(want, held) && want.why.is_none() {
            return Err("error: a call that asks for more than the sandbox gives needs \"why\": one sentence, shown to the operator as your words\nnext: ask again with \"why\"".into());
        }
        let reach = Reach {
            write: want.write,
            network: want.network,
            folders: want.names_folders(),
            outside: want.outside,
        };
        // Cleared says a standing or an approval let the call's reach pass.
        // Write is the agent's own, or the operator's yes to this very call.
        // The network also needs the clearance, and leaving the sandbox is
        // both at once.
        let cleared = self.approved(call);
        let approved = Approved {
            write: answered,
            network: answered || (cleared && held.network),
            // A folder to write beyond the tree is a write too.
            folders: answered || (cleared && (want.folders.is_empty() || held.write)),
            outside: answered || (cleared && held.write && held.network),
        };
        // Every agent that may use the shell may run a command; what it may
        // change is its grants' word.
        // The network is never the grant alone: a standing or the operator
        // cleared it as well.
        let held = Grants {
            network: false,
            ..held
        };
        match admit(Worker::Writer, held, contained, reach, approved) {
            Admission::Run {
                write,
                network,
                contained,
                ..
            } => Ok((write, network, !contained)),
            Admission::Refused(why) => Err(barred::said(why)),
        }
    }

    /// Whether the operator approved this exact call, spending the approval.
    fn approved(&self, call: &Call) -> bool {
        self.approvals
            .lock()
            .is_ok_and(|mut held| held.remove(&call.id.0))
    }
}

/// A rung above what the agent holds is asked with a reason.
fn needs_why(asked: &args::Asked, held: Grants) -> bool {
    use writfold_core::native::grants::{Effect, allows};
    asked.outside
        || asked.names_folders()
        || asked.network
        || (asked.write && !allows(held, Effect::Write))
}

/// How one contained process ended.
enum Ended {
    Exited(Option<i32>),
    TimedOut,
    /// The operator stopped it (#529).
    Cancelled,
    NotStarted(String),
}

/// How often rows reach the view while a command runs.
const ROWS_EVERY: Duration = Duration::from_millis(100);

/// Run the sandboxed command; stop it and its descendants at `timeout` or
/// when the operator stops it. Output reaches `progress` as it is produced,
/// coalesced: a view of the work, never the evidence. Output past what is
/// shown is retained as `kept_as`'s result.
fn supervise(
    mut cmd: std::process::Command,
    (timeout, stop): (Duration, &Arc<AtomicBool>),
    kept_as: Option<(&Retained, CallId)>,
    progress: &mut dyn FnMut(&str),
) -> (Ended, String) {
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(why) => return (Ended::NotStarted(why.to_string()), String::new()),
    };
    let (rows, seen) = std::sync::mpsc::sync_channel(64);
    let out = child.stdout.take().map(|s| keep::drain(s, rows.clone()));
    let err = child.stderr.take().map(|s| keep::drain(s, rows));
    let (start, mut shown_at, mut batch) = (Instant::now(), Instant::now(), Vec::new());
    // Whole rows: what follows the last line end waits for the rest of its
    // row, or for the end.
    let flush = |batch: &mut Vec<u8>, last: bool, progress: &mut dyn FnMut(&str)| {
        let rows = if last {
            batch.len()
        } else {
            (batch.iter().rposition(|byte| *byte == b'\n')).map_or(0, |at| at.saturating_add(1))
        };
        if rows > 0 {
            let rows: Vec<u8> = batch.drain(..rows).collect();
            progress(&String::from_utf8_lossy(&rows));
        }
    };
    let ended = loop {
        while let Ok(rows) = seen.try_recv() {
            batch.extend_from_slice(&rows);
        }
        if shown_at.elapsed() >= ROWS_EVERY {
            flush(&mut batch, false, progress);
            shown_at = Instant::now();
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ended::Exited(status.code()),
            Ok(None) if start.elapsed() >= timeout || stop.load(Ordering::SeqCst) => {
                // The sandbox's process namespace ends with it: every
                // descendant is stopped too.
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "the timeout is reported; a child that already ended cannot be killed"
                )]
                let _ = child.kill();
                stops::group(child.id());
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "reaping only; the timeout is reported"
                )]
                let _ = child.wait();
                break if stop.load(Ordering::SeqCst) {
                    Ended::Cancelled
                } else {
                    Ended::TimedOut
                };
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            Err(why) => break Ended::NotStarted(why.to_string()),
        }
    };
    let streams: Vec<(&str, keep::Drained)> = [("", out), ("stderr:\n", err)]
        .into_iter()
        .filter_map(|(name, handle)| Some((name, handle.map(std::thread::JoinHandle::join)?.ok()?)))
        .collect();
    while let Ok(rows) = seen.try_recv() {
        batch.extend_from_slice(&rows);
    }
    flush(&mut batch, true, progress);
    let text = shown(&streams, kept_as);
    (ended, text)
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

/// The command to spawn: an approved open run as the operator in the work
/// tree, or the contained one with what it was admitted for.
fn launch(
    (open, write, network): (bool, bool, bool),
    (tree, kb, program): (&std::path::Path, &std::path::Path, sandbox::Program<'_>),
    (more, roots): (&sandbox::Folders, &crate::roots::Roots),
    session: &str,
) -> std::process::Command {
    if open {
        sandbox::open(tree, program, session)
    } else {
        sandbox::command(tree, kb, program, (write, network), (more, roots), session)
    }
}

impl Tool for Run {
    fn name(&self) -> &'static str {
        "run"
    }

    fn kind(&self) -> Kind {
        Kind::Shell
    }

    fn cancel(&self, call: &Call) {
        self.stops.stop(call.id);
    }

    fn rights(&self, call: &Call, rights: Rights) {
        if let Ok(mut given) = self.given.lock() {
            given.insert(call.id.0, rights);
        }
    }

    fn approve(&self, call: &Call) {
        if let Ok(mut held) = self.approvals.lock() {
            held.insert(call.id.0);
        }
    }

    fn run(&self, call: &Call, progress: &mut dyn FnMut(&str)) -> Outcome {
        let want = match args::parse(&call.args) {
            Ok(want) => want,
            Err(why) => return failed(why),
        };
        let (write, network, open) = match self.admitted(call, &want) {
            Ok(admitted) => admitted,
            Err(why) => return failed(why),
        };
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let judged = |more| folders::as_judged(call, &more).map(|()| more);
        let more = match folders::resolved(&want, home.as_deref()).and_then(judged) {
            Ok(more) => more,
            Err(why) => return failed(why),
        };
        let root = match self.trees.root(call.agent, &self.tree) {
            Ok(root) => root,
            Err(why) => return failed(why),
        };
        let (Ok(tree), Ok(kb)) = (
            std::fs::canonicalize(&root),
            std::fs::canonicalize(self.trees.kb_for(call.agent, &self.tree, &self.kb)),
        ) else {
            return failed("the work tree or the KB cannot be resolved".into());
        };
        // One plain argv runs without a shell, so what an approval's prefix
        // names is what runs; anything else is read by `sh -c`.
        let words = writfold_harness::argv::words(&call.subject);
        let program = sandbox::Program::of(&call.subject, words.as_deref());
        let roots = self.roots.now();
        if !open && let Some(name) = program.missing(&roots) {
            let mut text = barred::missing(call.id, name, &self.roots);
            self.roots_note(&mut text);
            return failed(text);
        }
        // Only a command with nowhere to write can stand on the last walk.
        let reads = !write && more.write.is_empty();
        let (before, cached) = self.known.before((&tree, &kb), self.seen.writes(), reads);
        if write || open || !more.write.is_empty() {
            self.known.digests.before(&tree, &before);
        }
        let stop = self.stops.flag(call.id, call.agent);
        let command = launch(
            (open, write, network),
            (&tree, &kb, program),
            (&more, &roots),
            &self.session,
        );
        let (ended, mut text) = supervise(
            command,
            (want.timeout, &stop),
            Some((&self.retained, call.id)),
            progress,
        );
        self.stops.done(call.id);
        let mounts = blame::Mounts {
            tree: &tree,
            kb: &kb,
            contained: !open,
            write,
            folders: &more.write,
        };
        let cut = matches!(ended, Ended::Cancelled);
        let observed = self.attributed(mounts, (&before, cached), cut, call.id);
        if !open && matches!(ended, Ended::Exited(Some(code)) if code != 0) {
            text.push_str(&barred::no_sign_in(words.as_deref(), &roots));
            text.push_str(crate::roots::only_the_registry(&roots, &text).unwrap_or_default());
            if let Some(unloaded) = barred::unloaded(&text) {
                let note = barred::library(call.id, unloaded, &self.roots);
                text.push_str(&note);
            }
        }
        if !open {
            self.other_note(words.as_deref(), &tree, &mut text);
        }
        self.roots_note(&mut text);
        said::report(
            (ended, open, write || !more.write.is_empty(), want.timeout),
            &observed,
            &self.known.told,
            &mut text,
        )
    }
}

impl Run {
    /// A name a command starts that is not the file the operator's shell
    /// starts (#1112): the program it named, and those a project's files
    /// call for, which its own programs start by name.
    fn other_note(&self, words: Option<&[String]>, tree: &std::path::Path, text: &mut String) {
        let mut names = crate::roots::wanted(tree);
        let named = words.and_then(<[String]>::first);
        names.extend(named.map(String::as_str).filter(|name| !name.contains('/')));
        names.sort_unstable();
        names.dedup();
        for (name, theirs, got) in self.roots.now().others(&names) {
            text.push_str(&format!(
                "\nnote: in a command `{name}` is {}, not {} as in your shell, which commands are not shown\nnext: tell the operator; the next start asks to show it\n",
                got.display(),
                theirs.display()
            ));
        }
    }

    /// What the tool roots did or did not do, when it matters.
    fn roots_note(&self, text: &mut String) {
        let roots = self.roots.now();
        if let Some(why) = &roots.problem {
            text.push_str(&format!("\ntool roots: none bound: {why}\n"));
        } else if roots.waiting.is_some() {
            text.push_str("\ntool roots: the project declares some and the operator has not accepted them, so nothing is bound\nnext: the operator runs `writfold --kb DIR --run RUN --accept-tool-roots`\n");
        }
    }
}

#[cfg(test)]
mod tests;
