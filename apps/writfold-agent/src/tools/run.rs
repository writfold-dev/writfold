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
mod args;
mod inventory;
mod keep;
mod sandbox;
pub mod stops;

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
    Admission, Attribution, Barred, Landed, Producer, Reach, Worker, admit, attribute, credits,
};
use writfold_harness::id::CallId;
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool};

pub struct Run {
    pub tree: PathBuf,
    /// Where each child works (#526).
    pub trees: crate::trees::Trees,
    pub kb: PathBuf,
    /// What the session's agents hold. Which grants a session starts with
    /// is the host's; subagents' grants are #478.
    pub held: Grants,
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
    pub roots: crate::roots::Roots,
    /// Calls the operator's approval cleared (the engine's dispatch of a
    /// call above standing): each is spent by the run it clears.
    pub approvals: std::sync::Mutex<std::collections::BTreeSet<u64>>,
}

/// The next rung, said in the refusal: a call never widens by itself, and
/// the operator's approval of the exact call is what a rung above standing
/// needs; without it a rung is refused with the way to ask.
fn barred(why: Barred) -> String {
    let wait = "it needs the operator's approval of this exact call";
    match why {
        Barred::ReadOnly => "refused: a read-only worker runs no command".into(),
        Barred::NoShell => "refused: this agent holds no shell grant".into(),
        Barred::Write => format!("refused: the command asked to write and this agent holds no write grant; {wait}\nnext: run it without \"write\", or tell the operator which command to run"),
        Barred::Network => format!("refused: the command asked for the network and this agent holds no network grant; {wait}\nnext: run it without \"network\", or tell the operator which command to run"),
        Barred::Folder => format!("refused: the call names folders beyond the work tree; {wait}\nnext: run it inside the work tree, or tell the operator which folders it needs"),
        Barred::Outside => format!("refused: the call asked to run outside the sandbox; {wait}\nnext: run it inside the sandbox, or tell the operator which command to run"),
        Barred::Uncontained => "refused: containment (bubblewrap with user namespaces) is not available here, and a command runs uncontained only when the call asks for \"outside\" and the operator approves it\nnext: ask with \"outside\": true and a \"why\", which needs the operator's approval".into(),
    }
}

impl Run {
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
        || (asked.network && !allows(held, Effect::Network))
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
    let flush = |batch: &mut Vec<u8>, progress: &mut dyn FnMut(&str)| {
        if !batch.is_empty() {
            progress(&String::from_utf8_lossy(batch));
            batch.clear();
        }
    };
    let ended = loop {
        while let Ok(rows) = seen.try_recv() {
            batch.extend_from_slice(&rows);
        }
        if shown_at.elapsed() >= ROWS_EVERY {
            flush(&mut batch, progress);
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
    flush(&mut batch, progress);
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
    (tree, kb, line): (&std::path::Path, &std::path::Path, &str),
    (more, roots): (&sandbox::Folders, &crate::roots::Roots),
) -> std::process::Command {
    // One plain argv runs without a shell, so what an approval's prefix
    // names is what runs; anything else is read by `sh -c`.
    let words = writfold_harness::argv::words(line);
    let program = sandbox::Program::of(line, words.as_deref());
    if open {
        sandbox::open(tree, program)
    } else {
        sandbox::command(tree, kb, program, (write, network), (more, roots))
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
        let contained = if sandbox::available() {
            Fact::Met
        } else {
            Fact::Unmet
        };
        if needs_why(&want, self.held) && want.why.is_none() {
            return failed("refused: a call that asks for more than the sandbox gives needs \"why\": one sentence, shown to the operator as your words\nnext: ask again with \"why\"".into());
        }
        let reach = Reach {
            write: want.write,
            network: want.network,
            folders: want.names_folders(),
            outside: want.outside,
        };
        let admitted = admit(
            Worker::Writer,
            self.held,
            contained,
            reach,
            self.approved(call),
        );
        let (write, network, open) = match admitted {
            Admission::Run {
                write,
                network,
                contained,
                ..
            } => (write, network, !contained),
            Admission::Refused(why) => return failed(barred(why)),
        };
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let more = match self.folders(&want, home.as_deref()) {
            Ok(more) => more,
            Err(why) => return failed(format!("refused: {why}")),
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
        let (before, cached) = self.known.before(&tree, self.seen.writes(), !write);
        let stop = self.stops.flag(call.id, call.agent);
        let command = launch(
            (open, write, network),
            (&tree, &kb, &call.subject),
            (&more, &self.roots),
        );
        let (ended, mut text) = supervise(
            command,
            (want.timeout, &stop),
            Some((&self.retained, call.id)),
            progress,
        );
        self.stops.done(call.id);
        let attributed = self.attributed(
            (&tree, &kb),
            (&before, cached),
            (matches!(ended, Ended::Cancelled), write),
            (call.id, &mut text),
        );
        self.roots_note(&mut text);
        report((ended, open), attributed.0, &attributed.1, &mut text)
    }
}

impl Run {
    /// What the command changed in the tree, taken after the kill: never
    /// claimed complete for a stopped command, and against a cached
    /// inventory never attributed when someone else may have made the
    /// difference.
    fn attributed(
        &self,
        (tree, kb): (&std::path::Path, &std::path::Path),
        (before, cached): (&Arc<inventory::Inventory>, bool),
        (cut, write): (bool, bool),
        (call, text): (CallId, &mut String),
    ) -> (Attribution, Vec<PathBuf>) {
        let after = Arc::new(inventory::take(tree));
        let changed = inventory::changed(before, &after);
        for path in &changed {
            self.seen.moved(&tree.join(path));
        }
        self.known.keep(Arc::clone(&after), self.seen.writes());
        let places: Vec<Landed> = changed.iter().map(|path| landed(path, tree, kb)).collect();
        let unowned = cached && !changed.is_empty();
        let exact = before.complete && after.complete && !cut && !unowned;
        self.seen.shell_changed(call, (tree, &changed), exact);
        let attributed = match unowned {
            true => attribute(&[], false, write),
            false => attribute(&places, exact, write),
        };
        if unowned {
            text.push_str("\nthe tree differs from where the last command left it; the cause is unknown and is not attributed to this command\n");
        }
        (attributed, changed)
    }
}

impl Run {
    /// What the tool roots did or did not do, when it matters.
    fn roots_note(&self, text: &mut String) {
        if let Some(why) = &self.roots.problem {
            text.push_str(&format!("\ntool roots: none bound: {why}\n"));
        } else if self.roots.waiting.is_some() {
            text.push_str("\ntool roots: the project declares some and the operator has not accepted them, so nothing is bound\nnext: the operator runs `writfold-agent --kb DIR --run RUN --accept-tool-roots`\n");
        }
    }

    /// The folders an approved call named, resolved.
    fn folders(
        &self,
        want: &args::Asked,
        home: Option<&std::path::Path>,
    ) -> Result<sandbox::Folders, String> {
        let resolve = |names: &[String]| {
            names
                .iter()
                .map(|name| sandbox::resolve(name, home))
                .collect::<Result<Vec<_>, _>>()
        };
        Ok(sandbox::Folders {
            read: resolve(&want.read)?,
            write: resolve(&want.folders)?,
        })
    }
}

fn report(
    (ended, open): (Ended, bool),
    attributed: Attribution,
    changed: &[PathBuf],
    text: &mut String,
) -> Outcome {
    let status = match ended {
        Ended::Exited(code) => {
            text.push_str(&format!(
                "\nexit {}\n",
                code.map_or("signal".into(), |code| code.to_string())
            ));
            Status::Ok
        }
        Ended::TimedOut => {
            text.push_str("\ntimed out: the command and every process it started were stopped\n");
            Status::Error
        }
        Ended::Cancelled => {
            text.push_str(
                "\nstopped by the operator: the command and every process it started were stopped\n",
            );
            Status::Error
        }
        Ended::NotStarted(why) => return failed(format!("the command did not start: {why}")),
    };
    let listed: Vec<String> = changed
        .iter()
        .take(20)
        .map(|path| path.display().to_string())
        .collect();
    let status = match attributed {
        Attribution::Clean => {
            text.push_str("changed nothing on disk\n");
            status
        }
        Attribution::Changed(count) => {
            text.push_str(&format!("changed {count}: {}\n", listed.join(", ")));
            status
        }
        Attribution::Unknown => {
            text.push_str("what it changed on disk is unknown: the inventory was incomplete\n");
            status
        }
        Attribution::Violation => {
            text.push_str(&format!(
                "violation: it changed what it had no right to: {}\n",
                listed.join(", ")
            ));
            Status::Error
        }
    };
    if !credits(Producer::Command) {
        text.push_str("a command's exit is not a gate result; gates run with `kb gate run`\n");
    }
    text.push_str(&if open { opened() } else { containment() });
    Outcome {
        status,
        text: std::mem::take(text),
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Unknown,
            lines: None,
        },
    }
}

/// What an approved open run was: not contained, so what it changed
/// outside the work tree is not known.
fn opened() -> String {
    "ran outside the sandbox, as the operator approved this call: nothing contained it; changes inside the work tree are attributed as usual, changes elsewhere were not observed, so this result is never complete\n".to_owned()
}

/// What the sandbox is, and is not, stated with every result that ran a
/// command (#536): what contains it, and that the kernel is still trusted.
fn containment() -> String {
    match writfold_runtime::contain::seccomp::denied() {
        Some(count) => format!(
            "contained by namespaces, a read-only file system and a seccomp denylist of {count} system calls (a denied call fails with EPERM); the kernel is still trusted\n"
        ),
        None => "contained by namespaces and a read-only file system; no seccomp filter exists for this architecture, so the kernel is trusted\n".to_owned(),
    }
}

#[cfg(test)]
mod tests;
