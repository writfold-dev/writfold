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
mod own;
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
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use supervise::{Ended, supervise};
use writfold_core::guard::Fact;
use writfold_core::native::grants::Grants;
use writfold_core::native::run::{
    Admission, Approved, Attribution, Landed, Ran, Reach, Worker, admit, attribute, could,
    with_work,
};
use writfold_harness::claim::{Claimed, Claims};
use writfold_harness::did::Did;
use writfold_harness::id::AgentId;
use writfold_harness::id::CallId;
use writfold_harness::tool::{
    Allowed, Call, Coverage, Dropped, Kind, Outcome, Receipt, Status, Tool,
};
use writfold_harness::wants::{Act, At, Want};
use writfold_harness::wants::{Places, Wants};
use writfold_runtime::git::host;

pub struct Run {
    pub tree: PathBuf,
    /// Where each child works (#526).
    pub trees: crate::trees::Trees,
    pub kb: PathBuf,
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
    /// The session's ID, exported to every command as `WRITFOLD_SESSION`, so
    /// a Git hook it starts is never unnamed (`sites.whole`, #745).
    pub session: String,
}

impl Run {
    /// Before any tool of the session runs: the look at its start is done.
    pub(crate) fn settled(&self, say: &mut dyn FnMut(&str)) {
        repos::settled(&self.known.kept, say);
    }

    /// At the session's start: the repositories in the tree as they are now.
    pub(crate) fn remember(self) -> Self {
        repos::remember(&self.tree, &self.kb, &self.known.kept);
        self
    }

    /// What the proved admission gives this call: write, network, and
    /// whether it runs open; else why it does not run.
    pub(crate) fn admitted(
        &self,
        want: &args::Asked,
        (allowed, contained, args): (&Allowed, Fact, &str),
    ) -> Result<(bool, bool, bool), String> {
        let held = allowed.agent;
        if !allowed.does(Act::Run) {
            return Err("error: not run: the call's effects were not judged".into());
        }
        // What it asks to reach in a work folder is part of the tree.
        let named = |paths: &[String]| paths.iter().all(|path| self.work.named(path).is_some());
        let writes = want
            .folders
            .iter()
            .any(|path| self.work.named(path).is_some());
        let covered = want.names_folders() && named(&want.folders) && named(&want.read);
        if !allowed.open && needs_why(want, held, covered) && want.why.is_none() {
            return Err("error: a call that asks for more than the sandbox gives needs \"why\": one sentence, shown to the operator as your words\nnext: ask again with \"why\"".into());
        }
        // The sandbox gives what is held: what the call asked and the
        // engine let pass, and in open what nothing turns off. With the free
        // run held there is no sandbox.
        let free = allowed.free();
        let tree = allowed.open && allowed.holds(Act::Write, At::Tree);
        let reached = allowed.does(Act::Reach);
        let reach = Reach {
            write: want.write || writes || tree || free,
            network: want.network || (allowed.open && reached),
            folders: want.names_folders(),
            outside: want.outside || free,
        };
        let reach = with_work(reach, covered, writes);
        // Write is the agent's own, or the operator's yes to this very call.
        // The network is never the grant alone: it was held as an effect too.
        let approved = Approved {
            write: allowed.answered || free || tree,
            network: allowed.answered || (reached && held.network),
            // A folder to write beyond the tree is a write too.
            folders: allowed.answered
                || free
                || !want.names_folders()
                || ((allowed.does(Act::Read) || allowed.does(Act::Write))
                    && (want.folders.is_empty() || held.write)),
            outside: allowed.answered || free,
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
            Admission::Refused(why) => Err(barred::said(why, args)),
        }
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

/// Said first: what a `no` took from a command judged in open, or which
/// earlier yes ran it past the sandbox with no box, which the journal keeps
/// with the result.
fn say_first(allowed: &Allowed, text: &mut String) {
    if let Some(approval) = allowed.answered_by() {
        let line = format!(
            "ran with no box: approval {approval} of this session said yes to this exact command line\n"
        );
        text.insert_str(0, &line);
    }
    if let Some(Dropped { why, .. }) = allowed.dropped.first() {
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
        sandbox::open(tree, kb, program, session)
    } else {
        sandbox::command(tree, kb, program, (write, network), (more, roots), session)
    }
}

/// The command is claimed just before it starts, and the run with no
/// sandbox when it is taken. What it does inside is held by the sandbox,
/// not claimed.
fn claim_command<'c>(
    claims: &'c Claims<'_>,
    line: &str,
    open: bool,
) -> Result<Claimed<'c>, String> {
    let words = crate::tools::effects::command(line);
    let ran = claims.act(Want::new(Act::Run, At::Tree, words.clone()))?;
    match open {
        true => claims.act(Want::new(Act::Run, At::Guarded, words)),
        false => Ok(ran),
    }
}

impl Tool for Run {
    fn name(&self) -> &'static str {
        "run"
    }

    fn kind(&self) -> Kind {
        Kind::Shell
    }

    fn effects(&self, agent: AgentId, want: &Call, places: &dyn Places) -> Result<Wants, String> {
        crate::tools::effects::run(agent, want, places)
    }

    fn cancel(&self, call: &Call) {
        self.stops.stop(call.id);
    }

    fn run(&self, call: &Call, claims: &Claims<'_>, progress: &mut dyn FnMut(&str)) -> Outcome {
        let allowed: &Allowed = claims;
        let want = match args::parse(&call.args) {
            Ok(want) => want,
            Err(why) => return failed(why),
        };
        let (write, network, open) =
            match self.admitted(&want, (allowed, containment(), &call.args)) {
                Ok(admitted) => admitted,
                Err(why) => return failed(why),
            };
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let judged = |more| folders::as_judged(call, &more).map(|()| more);
        let mut more = match folders::resolved(&want, home.as_deref()).and_then(judged) {
            Ok(more) => more,
            Err(why) => return failed(why),
        };
        let (tree, kb) = match self.placed(call) {
            Ok(placed) => placed,
            Err(why) => return failed(why),
        };
        // One plain argv runs without a shell: an approval's prefix names it.
        let words = writfold_harness::argv::words(&call.subject);
        let program = sandbox::Program::of(&call.subject, words.as_deref());
        let roots = self.roots.now();
        if let Some(text) = self.unshown(call.id, &program, (&roots, open)) {
            return failed(text);
        }
        more.work = self.work_now(home.as_deref(), &roots);
        (self.known.once).shown(format!("{:?}{:?}", roots.bind, more.work));
        let looked = match self.looked(&mut more, (&tree, &kb), (write, open)) {
            Ok(looked) => looked,
            Err(why) => return failed(why),
        };
        let stop = self.stops.flag(call.id, call.agent);
        let written = written(write, &tree, &more);
        let guards = host_guards(open, &written);
        let command = launch(
            (open, write, network),
            (&tree, &kb, program),
            (&more, &roots),
            &self.session,
        );
        let claimed = match claim_command(claims, &call.subject, open) {
            Ok(claimed) => claimed,
            Err(why) => return failed(why),
        };
        let (ended, mut text) = supervise(
            &claimed,
            command,
            (want.timeout, &stop),
            Some((&self.retained, call.id)),
            progress,
        );
        self.stops.done(call.id);
        drop(guards);
        let cut = matches!(ended, Ended::Cancelled);
        let ran_in = (tree.as_path(), kb.as_path());
        let watched_cut = looked.watched.cut;
        let observed = self.observed(ran_in, (open, write), (&more, looked), (cut, call.id));
        let failed = matches!(ended, Ended::Exited(Some(code)) if code != 0);
        let ran = (words.as_deref(), &roots);
        self.under(
            call,
            (open, failed),
            ran,
            (&tree, &written, (&more.keep, watched_cut)),
            &mut text,
        );
        say_first(allowed, &mut text);
        said::report(
            (ended, open, write || !more.write.is_empty(), want.timeout),
            &observed,
            (&self.known, call.agent),
            &mut text,
        )
    }
}

/// What the host Git fence is told while a command runs
/// (`writfold_runtime::git::host`): what can write where, or that it is
/// outside and what it makes is the operator's.
fn host_guards(open: bool, written: &[PathBuf]) -> (Option<host::Writing>, Option<host::Outside>) {
    let outside = open.then(host::outside);
    ((!open).then(|| host::writing(written)), outside)
}

/// Every folder the contained command may write.
fn written(write: bool, tree: &Path, more: &sandbox::Folders) -> Vec<PathBuf> {
    let own = write.then(|| std::iter::once(tree).chain(more.work.iter().map(PathBuf::as_path)));
    (own.into_iter().flatten())
        .map(Path::to_owned)
        .chain(more.write.iter().cloned())
        .collect()
}

/// What was there before a command ran.
struct Looked {
    before: Arc<inventory::Inventory>,
    cached: bool,
    beside: Vec<blame::Before>,
    watched: repos::Watched,
}

impl Run {
    /// Why a contained command cannot run: the sandbox does not show its
    /// program.
    fn unshown(
        &self,
        call: CallId,
        program: &sandbox::Program<'_>,
        (roots, open): (&crate::roots::Roots, bool),
    ) -> Option<String> {
        let name = program.missing(roots).filter(|_| !open)?;
        let mut text = barred::missing(call, name, &self.roots);
        self.roots_note(false, &mut text);
        Some(text)
    }

    /// The work tree the call's agent runs in, and its KB, resolved.
    fn placed(&self, call: &Call) -> Result<(PathBuf, PathBuf), String> {
        let root = self.trees.root(call.agent, &self.tree)?;
        let kb = self.trees.kb_for(call.agent, &self.tree, &self.kb);
        match (std::fs::canonicalize(&root), std::fs::canonicalize(kb)) {
            (Ok(tree), Ok(kb)) => Ok((tree, kb)),
            _ => Err("the work tree or the KB cannot be resolved".into()),
        }
    }

    /// The tree and the work folders as they are before the command, and
    /// what in them it is kept from (#1293, #1337).
    fn looked(
        &self,
        more: &mut sandbox::Folders,
        (tree, kb): (&Path, &Path),
        (write, open): (bool, bool),
    ) -> Result<Looked, String> {
        // Only a command with nowhere to write can stand on the last walk.
        let reads = !write && more.write.is_empty();
        let (before, cached) = self.known.before((tree, kb), self.seen.writes(), reads);
        if write || open || !more.write.is_empty() {
            self.known.digests.before(tree, &before);
        }
        // A work folder can change only under a command that writes.
        let beside = self.folders_before(more, kb, write || open);
        let watched = match !open && (write || !more.write.is_empty()) {
            true => repos::protect(more, tree, &before, &self.known.kept),
            false => repos::Watched::default(),
        };
        match repos::too_many(&more.keep).filter(|_| !open) {
            Some(why) => Err(why),
            None => Ok(Looked {
                before,
                cached,
                beside,
                watched,
            }),
        }
    }

    /// The notes that go under what the command printed.
    fn under(
        &self,
        call: &Call,
        (open, failed): (bool, bool),
        (words, roots): (Option<&[String]>, &crate::roots::Roots),
        (tree, written, kept): (&Path, &[PathBuf], (&[PathBuf], bool)),
        text: &mut String,
    ) {
        if !open {
            if failed {
                self.failure_notes(call, (words, roots), text);
            }
            own::notes(failed, (tree, written), text);
            repos::note(failed, tree, kept, text);
            self.other_note(words, tree, text);
        }
        self.roots_note(open, text);
        self.lost_note(text);
    }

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
            // For a name the model gave, no path of the operator's is said.
            let is = if named.is_some_and(|named| named == name) {
                format!("another program of the name `{name}` stands on your PATH")
            } else {
                let (got, theirs) = (got.display(), theirs.display());
                format!(
                    "in a command `{name}` is {got}, not {theirs} as in your shell, which commands are not shown"
                )
            };
            text.push_str(&format!(
                "\nnote: {is}\nnext: tell the operator; the next start asks to show it\n"
            ));
        }
    }

    /// What the tool roots did or did not do, when it matters. A command
    /// with no sandbox sees what a root would have shown, so roots nobody
    /// accepted are nothing to it (#1350).
    fn roots_note(&self, free: bool, text: &mut String) {
        let roots = self.roots.now();
        if let Some(why) = &roots.problem {
            text.push_str(&format!("\ntool roots: none bound: {why}\n"));
        } else if roots.waiting.is_some() && !free {
            text.push_str("\ntool roots: the project declares some and the operator has not accepted them, so nothing is bound\nnext: the operator runs `writfold --kb DIR --run RUN --accept-tool-roots`\n");
        }
        for (library, why) in roots.unshown_libraries().iter().filter(|_| !free) {
            let library = library.display();
            text.push_str(&format!(
                "\ntool roots: {library} is not shown: {why}\nnext: tell the operator; the next start asks about what is loaded then\n"
            ));
        }
    }
}

#[cfg(test)]
mod tests;
