//! The harness's real tools (#483): `read` a file or a line range of the
//! work tree, `edit`, one exact replacement in a file read at its present
//! bytes (#455), `run`, one contained command (#456), `kb`, one Core verb line run in process, and `skill`, a
//! declared skill loaded by ID (#466). Each performs
//! its effect and nothing else; whether it may run was decided at its
//! site, and what its result may claim is the proved `native::receipt`
//! (#468). Tested-only adapters: file and Git IO, argument splitting.
mod adopt;
mod beyond;
mod commit;
mod deliver;
mod edit;
pub(crate) mod effects;
mod ignored;
pub(crate) mod kb;
pub(crate) mod read;
pub(crate) mod report;
mod retain;
pub(crate) mod run;
pub(crate) mod search;
mod skill;
mod web;

pub use adopt::Adopt;
pub use commit::{Commit, Worktree};
pub use deliver::{Deliver, Publish, Where as Delivering};
pub use edit::Edit;
pub use kb::Kb;
#[cfg(test)]
pub(crate) use kb::network_approved;
#[cfg(test)]
pub(crate) use read::pinned_at;
pub(crate) use read::pinned_if;
pub use read::{Pins, Read};
pub use report::Report;
pub use retain::Retained;
pub use run::Run;
pub use search::Search;
pub use skill::Skill;
use std::path::Path;
pub use web::Web;
use writfold_core::native::run::Landed;
use writfold_harness::{
    port::Tools,
    tool::{Allowed, Call, Coverage, Outcome, Receipt, Status, Tool},
    wants::{Act, Unread, Want},
};

/// Where a path of the work tree (relative to it) lies: `.git` at any
/// depth, `.writfold/` and the KB are reserved, and no tool writes there.
/// What a change to a reserved place means is the proved
/// `native::run::attribute` (`violation_survives_gap`).
pub(crate) fn landed(path: &Path, tree: &Path, kb: &Path) -> Landed {
    let first = path.components().next();
    let reserved = path.components().any(|part| part.as_os_str() == ".git")
        || first.is_some_and(|part| part.as_os_str() == ".writfold")
        || (kb != tree && tree.join(path).starts_with(kb));
    if reserved {
        Landed::Reserved
    } else {
        Landed::Granted
    }
}

fn failed(text: String) -> Outcome {
    Outcome {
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

/// A claim for a test that calls a helper by itself.
#[cfg(test)]
pub(crate) fn claimed() -> writfold_harness::claim::Claimed {
    let call = Call {
        tool: "run".into(),
        kind: writfold_harness::tool::Kind::Shell,
        id: writfold_harness::id::CallId(0),
        agent: writfold_harness::id::AgentId::MAIN,
        subject: String::new(),
        args: String::new(),
        net: false,
        shows: Vec::new(),
        commit: None,
    };
    let allowed = Allowed::host(Vec::new());
    let claims = writfold_harness::claim::Claims::unchecked(&call, &allowed, &Unread);
    let claim = claims.act(Want::tree(Act::Run));
    claim.unwrap_or_else(|why| panic!("an unchecked claim passes: {why}"))
}

/// The words of a `kb` verb line.
pub(crate) fn kb_words(line: &str) -> Result<Vec<String>, String> {
    kb::words(line)
}

/// Whether `read`'s subject names what a tool of this session kept.
pub(crate) fn kept(subject: &str) -> bool {
    retain::agent_of(subject).is_some() || retain::call_of(subject).is_some()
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
    pub web: Web,
    pub adopt: Adopt,
    pub report: Report,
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
            "web" => Some(&self.web),
            "adopt" => Some(&self.adopt),
            "report" => Some(&self.report),
            _ => None,
        }
    }

    fn work(&self, folders: &[String]) {
        self.run.work.set(folders);
    }

    fn lost_work(&self) -> Vec<String> {
        self.run.work.lost()
    }

    fn grow(&self, agent: writfold_harness::id::AgentId, number: u64) {
        self.trees.grow(agent, number);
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
            _ => None,
        }
    }

    fn seal(&self, agent: writfold_harness::id::AgentId) -> String {
        self.trees.seal(agent)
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
