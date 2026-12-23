//! The harness's real tools (#483): `read` a file or a line range of the
//! work tree, `edit`, one exact replacement in a file read at its present
//! bytes (#455), `run`, one contained command (#456), `kb`, one Core verb line run in process, and `skill`, a
//! declared skill loaded by ID (#466). Each performs
//! its effect and nothing else; whether it may run was decided at its
//! site, and what its result may claim is the proved `native::receipt`
//! (#468). Tested-only adapters: file and Git IO, argument splitting.
mod adopt;
mod deliver;
mod edit;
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
pub use deliver::{Deliver, Publish, Where as Delivering};
pub use edit::Edit;
pub use kb::Kb;
pub(crate) use read::pinned_at;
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
    tool::{Coverage, Outcome, Receipt, Status, Tool},
};

/// What a session's agents hold until grants are configured (#478): no
/// network; everything else the tools offer. Delivering and publishing are
/// held (#469) because each is judged at its own site and a KB with no
/// route in `guard.toml` has nothing to publish through.
pub const SESSION_GRANTS: writfold_core::native::grants::Grants =
    writfold_core::native::grants::Grants {
        read: true,
        write: true,
        shell: true,
        network: false,
        kb: true,
        gate: true,
        plan: true,
        skill: true,
        spawn: true,
        mail: true,
        deliver: true,
        publish: true,
        // No tool makes a commit yet (#853).
        commit: false,
        ask: true,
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

/// The session's tools: exactly `read`, `search`, `edit`, `run`, `kb`, `skill`, `deliver`, `publish`, `web` and `report`.
pub struct CoreTools {
    pub read: Read,
    pub edit: Edit,
    pub run: Run,
    pub search: Search,
    pub kb: Kb,
    pub skill: Skill,
    pub deliver: Deliver,
    pub publish: Publish,
    pub web: Web,
    pub adopt: Adopt,
    pub report: Report,
    /// The session's background tasks (#989).
    pub tasks: std::sync::Arc<run::tasks::Host>,
    /// Where each child works (#526).
    pub trees: crate::trees::Trees,
}

impl Tools for CoreTools {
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
            "web" => Some(&self.web),
            "adopt" => Some(&self.adopt),
            "report" => Some(&self.report),
            "task" => Some(&*self.tasks),
            _ => None,
        }
    }

    fn task_foreseen(
        &self,
        call: &writfold_harness::tool::Call,
    ) -> Option<writfold_harness::event::TaskFact> {
        self.tasks.foreseen(call)
    }

    fn task_fact(
        &self,
        call: &writfold_harness::tool::Call,
    ) -> Option<Result<writfold_harness::event::TaskFact, String>> {
        self.tasks.fact(call)
    }

    fn task(&self, order: &writfold_harness::event::TaskOrder) -> Result<(), String> {
        self.tasks.order(order)
    }

    fn task_facts(&self) -> Vec<writfold_harness::event::TaskFact> {
        self.tasks.facts()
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
        _agent: writfold_harness::id::AgentId,
        tool: &str,
        args: &str,
    ) -> Vec<writfold_harness::event::Shown> {
        if tool != "run" {
            return Vec::new();
        }
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        run::folders::shown(args, home.as_deref(), &self.run.roots.now())
    }

    fn seal(&self, agent: writfold_harness::id::AgentId) -> String {
        self.trees.seal(agent)
    }
}
