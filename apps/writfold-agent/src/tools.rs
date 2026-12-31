//! The harness's real tools (#483): `read` a file or a line range of the
//! work tree, `edit`, one exact replacement in a file read at its present
//! bytes (#455), `run`, one contained command (#456), `kb`, one Core verb line run in process, and `skill`, a
//! declared skill loaded by ID (#466). Each performs
//! its effect and nothing else; whether it may run was decided at its
//! site, and what its result may claim is the proved `native::receipt`
//! (#468). Tested-only adapters: file and Git IO, argument splitting.
mod adopt;
mod beyond;
#[cfg(test)]
mod claimed;
mod commit;
mod compose;
mod deliver;
pub(crate) mod edit;
pub(crate) mod effects;
mod ignored;
pub(crate) mod kb;
pub(crate) mod read;
pub(crate) mod report;
mod retain;
pub(crate) mod run;
pub(crate) mod search;
mod shared;
mod skill;
pub(crate) mod tasks;
pub mod web;

pub use adopt::Adopt;
pub use commit::{Commit, Forward, Merge, ProvenanceContext, Push, Worktree};
pub use deliver::{Deliver, Publish, Where as Delivering};
pub use edit::Edit;
#[cfg(test)]
pub(crate) use kb::network_approved;
pub use kb::{Kb, Names};
#[cfg(test)]
pub(crate) use read::pinned_at;
pub(crate) use read::pinned_if;
pub use read::{Pins, Read};
pub use report::Report;
pub use retain::Retained;
pub use run::Run;
pub use search::Search;
pub(crate) use shared::SharedTools;
pub use skill::Skill;
use std::path::Path;
pub use web::Web;
use writfold_core::native::run::Landed;
use writfold_harness::{
    port::{Grown, Tools},
    tool::{Allowed, Call, Coverage, Outcome, Receipt, Status, Tool},
    wants::{Act, Unread, Want},
};

/// Whether `path` is or lies in a folder of the tree that is Git's state by
/// what it holds, whatever its name (#1337).
fn in_git_directory(path: &Path, tree: &Path) -> bool {
    (path.ancestors())
        .filter(|at| !at.as_os_str().is_empty())
        .any(|at| writfold_runtime::contain::gitdir::is_git_state(&tree.join(at)))
}

/// Where a path of the work tree (relative to it) lies: `.git` at any
/// depth, a Git directory of another name, `.writfold/` and the KB are
/// reserved, and no tool writes there.
/// What a change to a reserved place means is the proved
/// `native::run::attribute` (`violation_survives_gap`).
pub(crate) fn landed(path: &Path, tree: &Path, kb: &Path) -> Landed {
    let first = path.components().next();
    let reserved = path.components().any(|part| part.as_os_str() == ".git")
        || first.is_some_and(|part| part.as_os_str() == ".writfold")
        || (kb != tree && tree.join(path).starts_with(kb))
        || in_git_directory(path, tree);
    if reserved {
        Landed::Reserved
    } else {
        Landed::Granted
    }
}

/// The bytes of the regular file `path` leads to; a pipe or a device is
/// refused, not waited for.
fn bytes_of(path: &Path) -> std::io::Result<Vec<u8>> {
    all_of(writfold_runtime::fs::open_regular_file(path)?)
}

fn all_of(mut file: std::fs::File) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut file, &mut bytes)?;
    Ok(bytes)
}

fn failed(text: String) -> Outcome {
    Outcome {
        pictures: Vec::new(),
        did: Vec::new(),
        status: Status::Error,
        text,
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Unknown,
            lines: None,
        },
    }
}

/// A tool the host itself uses, holding `act` on the tree and nothing else
/// (#1430).
pub(crate) fn hosted(tool: &dyn Tool, call: &Call, act: Act) -> Outcome {
    let allowed = Allowed::host(vec![Want::tree(act)]);
    writfold_harness::tool::perform(tool, call, (&allowed, &Unread), &mut |_| {})
}

/// A tool run for what it does, apart from what it may: its own tests.
#[cfg(test)]
pub(crate) fn tried(
    tool: &dyn Tool,
    call: &Call,
    allowed: &Allowed,
    progress: &mut dyn FnMut(&str),
) -> Outcome {
    let claims = writfold_harness::claim::Claims::unchecked(call, allowed, &Unread);
    tool.run(call, &claims, progress)
}

/// [`tried`] for a test that looks at neither the permit nor the rows.
#[cfg(test)]
pub(crate) fn done(tool: &dyn Tool, call: &Call) -> Outcome {
    tried(tool, call, &Allowed::host(Vec::new()), &mut |_| {})
}

/// The words of a `kb` verb line.
pub(crate) fn kb_words(line: &str) -> Result<Vec<String>, String> {
    kb::words(line)
}

/// The session's tools: exactly `read`, `search`, `edit`, `run`, `kb`, `skill`, `deliver`, `publish`, `commit`, `worktree`, `web` and `report`.
pub struct CoreTools {
    pub read: Read,
    pub edit: Edit,
    pub run: Run,
    pub search: Search,
    pub kb: Kb,
    pub skill: Skill,
    pub deliver: Deliver,
    pub publish: Publish,
    pub commit: Commit,
    pub worktree: Worktree,
    pub push: Push,
    pub forward: Forward,
    pub merge: Merge,
    pub web: Web,
    pub adopt: Adopt,
    pub report: Report,
    pub compose: crate::compose::host::ComposeTool,
    pub task: tasks::TaskTool,
    /// Where each child works (#526).
    pub trees: crate::trees::Trees,
}

impl Tools for CoreTools {
    fn places(&self) -> &dyn writfold_harness::wants::Places {
        self
    }

    fn find(&self, name: &str) -> Option<&dyn Tool> {
        match name {
            "read" => Some(&self.read),
            "edit" => Some(&self.edit),
            "run" => Some(&self.run),
            "search" => Some(&self.search),
            "kb" => Some(&self.kb),
            "skill" => Some(&self.skill),
            "deliver" => Some(&self.deliver),
            "publish" => Some(&self.publish),
            "commit" => Some(&self.commit),
            "worktree" => Some(&self.worktree),
            "push" => Some(&self.push),
            "forward" => Some(&self.forward),
            "merge" => Some(&self.merge),
            "web" => Some(&self.web),
            "adopt" => Some(&self.adopt),
            "report" => Some(&self.report),
            "compose" => Some(&self.compose),
            "task" => Some(&self.task),
            _ => None,
        }
    }

    fn notices(&self) -> Vec<String> {
        self.trees.take_notices()
    }

    fn held_in(&self) {
        writfold_runtime::git::host::child_held_in();
    }

    fn mode(&self, shown: &writfold_harness::event::ModeShown) {
        crate::filters::follow(shown);
        self.run.known.once.follow(shown.mode);
    }

    fn forgot(&self) {
        self.run.known.once.forget();
    }

    fn ready(&self, say: &mut dyn FnMut(&str)) {
        // No tool writes an ignore rule under the look at the start (#1337).
        self.run.settled(say);
    }

    fn work(&self, folders: &[String]) {
        self.run.work.set(folders);
    }

    fn shown(&self, folders: &[String]) {
        self.worktree.shown.set(folders);
    }

    fn lost_work(&self) -> Vec<String> {
        self.run.work.lost()
    }

    fn grow(&self, agent: writfold_harness::id::AgentId, number: u64) -> Grown {
        self.trees.grow(agent, number)
    }

    fn needs_network(
        &self,
        agent: writfold_harness::id::AgentId,
        tool: &str,
        subject: &str,
    ) -> bool {
        tool == "kb" && self.kb.gate_needs_network(agent, subject)
    }

    fn shows(
        &self,
        agent: writfold_harness::id::AgentId,
        tool: &str,
        (subject, args): (&str, &str),
    ) -> Vec<writfold_harness::event::Shown> {
        if !matches!(tool, "run" | "read" | "search" | "edit") {
            return Vec::new();
        }
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let roots = self.run.roots.now();
        let at = crate::work::Session {
            tree: &self.run.tree,
            kb: &self.run.kb,
            home: home.as_deref(),
            roots: &roots,
        };
        match tool {
            "run" => run::folders::shown(args, at),
            _ => {
                let base = self.trees.root(agent, &self.run.tree);
                let base = base.unwrap_or_else(|_| self.run.tree.clone());
                beyond::shown((tool, subject, args), (agent, &base), (self, at))
            }
        }
    }

    fn plans(
        &self,
        agent: writfold_harness::id::AgentId,
        tool: &str,
        args: &str,
    ) -> Option<writfold_harness::event::PlannedCommit> {
        match tool {
            "commit" => self.commit.planned(agent, args),
            "worktree" => self.worktree.planned(agent, args),
            "push" => self.push.planned(agent, args),
            "forward" => self.forward.planned(agent, args),
            "merge" => self.merge.planned(agent, args),
            _ => None,
        }
    }

    fn seal(&self, agent: writfold_harness::id::AgentId) -> String {
        self.trees.seal(agent)
    }

    fn stop_task(&self, id: u64) {
        drop(
            self.task
                .manager
                .stop(id, writfold_core::native::task::Stopper::Operator),
        );
    }

    fn addressed(
        &self,
        agent: writfold_harness::id::AgentId,
        parent: Option<writfold_harness::id::AgentId>,
        address: &str,
    ) {
        self.read.retained.addressed(agent, parent, address);
    }

    fn record_call(
        &self,
        agent: writfold_harness::id::AgentId,
        call: writfold_harness::id::CallId,
        local: u64,
    ) {
        self.read.retained.record_call(agent, call, local);
    }

    fn start_compose(
        &self,
        call: &Call,
        _allowed: &Allowed,
    ) -> Option<Box<dyn writfold_harness::port::LookScript>> {
        Some(crate::compose::host::ComposeScript::start(call))
    }

    fn run_compose_look(
        &self,
        call: &Call,
        allowed: &Allowed,
    ) -> writfold_harness::port::LookAnswer {
        compose::run_look(self, call, allowed)
    }
}

#[cfg(test)]
pub(crate) fn ignored_folders(
    tree: &std::path::Path,
    kb: &std::path::Path,
) -> Option<std::collections::BTreeSet<std::path::PathBuf>> {
    ignored::folders(tree, kb)
}

#[cfg(test)]
pub(crate) fn ignored_rows(tree: &std::path::Path) -> Option<Vec<Vec<u8>>> {
    ignored::rows(tree, &|| false)
}
