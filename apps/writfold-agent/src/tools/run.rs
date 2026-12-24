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
mod group;
mod inventory;
mod keep;
mod repos;
mod said;
pub(crate) mod sandbox;
mod shell;
pub mod stops;
mod supervise;
mod unknown;
pub(crate) use repos::repositories;

use super::retain::Retained;
use super::{failed, landed};
use crate::seen::Seen;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use supervise::{Ended, supervise};
use writfold_core::guard::Fact;
use writfold_core::native::grants::Grants;
use writfold_core::native::run::{
    Admission, Approved, Attribution, Landed, Ran, Reach, Worker, admit, attribute, could,
    with_work,
};
use writfold_harness::did::Did;
use writfold_harness::event::Wanted;
use writfold_harness::id::AgentId;
use writfold_harness::id::CallId;
use writfold_harness::tool::{
    Call, Coverage, Kept, Kind, Open, Outcome, Receipt, Rights, Status, Tool,
};
use writfold_harness::wants::{Places, Wants};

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
    /// The work folders (#1293).
    pub work: crate::work::Folders,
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
    pub(crate) fn admitted(
        &self,
        call: &Call,
        want: &args::Asked,
        contained: Fact,
    ) -> Result<(bool, bool, bool), String> {
        let rights = self.given.lock().ok();
        let Some(Rights {
            held,
            answered,
            open,
        }) = rights.and_then(|mut given| given.remove(&call.id.0))
        else {
            return Err("error: not run: no rights were given for this call".into());
        };
        // What it asks to reach in a work folder is part of the tree.
        let named = |paths: &[String]| paths.iter().all(|path| self.work.named(path).is_some());
        let writes = want
            .folders
            .iter()
            .any(|path| self.work.named(path).is_some());
        let covered = want.names_folders() && named(&want.folders) && named(&want.read);
        if open == Open::No && needs_why(want, held, covered) && want.why.is_none() {
            return Err("error: a call that asks for more than the sandbox gives needs \"why\": one sentence, shown to the operator as your words\nnext: ask again with \"why\"".into());
        }
        // Judged in open, a command runs with no sandbox unless the engine
        // kept it in; kept in, it gets what nothing turns off.
        let unsandboxed = open == Open::Free;
        let (spare_write, spare_network) = match open {
            Open::Contained { write, network, .. } => (write, network),
            Open::No | Open::Free => (false, false),
        };
        let reach = Reach {
            write: want.write || writes || unsandboxed || spare_write,
            network: want.network || spare_network,
            folders: want.names_folders(),
            outside: want.outside || unsandboxed,
        };
        let reach = with_work(reach, covered, writes);
        // Cleared says a standing or an approval let the call's reach pass.
        // Write is the agent's own, or the operator's yes to this very call.
        // The network also needs the clearance, and leaving the sandbox is
        // both at once.
        let cleared = self.approved(call);
        let approved = Approved {
            write: answered || unsandboxed || spare_write,
            network: answered || spare_network || (cleared && held.network),
            // A folder to write beyond the tree is a write too.
            folders: answered
                || unsandboxed
                || (cleared && (want.folders.is_empty() || held.write)),
            outside: answered || unsandboxed || (cleared && held.write && held.network),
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

    /// Why a command judged in open stays in the sandbox.
    fn kept_in(&self, call: &Call) -> Option<Kept> {
        let given = self.given.lock().ok()?;
        match given.get(&call.id.0)?.open {
            Open::Contained { why, .. } => Some(why),
            Open::No | Open::Free => None,
        }
    }

    /// Whether the operator approved this exact call, spending the approval.
    fn approved(&self, call: &Call) -> bool {
        self.approvals
            .lock()
            .is_ok_and(|mut held| held.remove(&call.id.0))
    }
}

/// Whether the sandbox can be had here.
fn containment() -> Fact {
    if sandbox::available() {
        Fact::Met
    } else {
        Fact::Unmet
    }
}

/// What a `no` took from a command judged in open is said first.
fn say_first(kept: Option<Kept>, text: &mut String) {
    if let Some(why) = kept {
        text.insert_str(0, &format!("{}\n", why.line()));
    }
}

/// A rung above what the agent holds is asked with a reason.
fn needs_why(asked: &args::Asked, held: Grants, worked: bool) -> bool {
    use writfold_core::native::grants::{Effect, allows};
    asked.outside
        || (asked.names_folders() && !worked)
        || asked.network
        || (asked.write && !allows(held, Effect::Write))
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

    fn effects(&self, agent: AgentId, want: &Wanted, places: &dyn Places) -> Result<Wants, String> {
        crate::effects::run(agent, want, places)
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
        let kept = self.kept_in(call);
        let (write, network, open) = match self.admitted(call, &want, containment()) {
            Ok(admitted) => admitted,
            Err(why) => return failed(why),
        };
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let judged = |more| folders::as_judged(call, &more).map(|()| more);
        let mut more = match folders::resolved(&want, home.as_deref()).and_then(judged) {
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
        more.work = self.work_now(home.as_deref(), &roots);
        // Only a command with nowhere to write can stand on the last walk.
        let reads = !write && more.write.is_empty();
        let (before, cached) = self.known.before((&tree, &kb), self.seen.writes(), reads);
        if write || open || !more.write.is_empty() {
            self.known.digests.before(&tree, &before);
        }
        // A work folder can change only under a command that writes.
        let beside = self.folders_before(&mut more, &kb, write || open);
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
        let observed = self.attributed(mounts, (&before, cached), beside, cut, call.id);
        if !open && matches!(ended, Ended::Exited(Some(code)) if code != 0) {
            self.failure_notes(call, (words.as_deref(), &roots), &mut text);
        }
        self.roots_note(&mut text);
        self.lost_note(&mut text);
        say_first(kept, &mut text);
        said::report(
            (ended, open, write || !more.write.is_empty(), want.timeout),
            &observed,
            &self.known.told,
            &mut text,
        )
    }
}

impl Run {
    /// What to add under a contained command that failed: why the sandbox
    /// or the shell may be the reason.
    fn failure_notes(
        &self,
        call: &Call,
        (words, roots): (Option<&[String]>, &crate::roots::Roots),
        text: &mut String,
    ) {
        // Only a line that is no plain argv is read by a shell.
        if words.is_none() {
            let notes = shell::notes(&call.subject, text);
            text.push_str(&notes);
        }
        text.push_str(barred::browser(text));
        text.push_str(&barred::no_sign_in(words, roots));
        text.push_str(crate::roots::only_the_registry(roots, text).unwrap_or_default());
        if let Some(unloaded) = barred::unloaded(text) {
            let note = barred::library(call.id, unloaded, &self.roots);
            text.push_str(&note);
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
