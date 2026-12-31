//! Pure state tracking and conflict classification for concurrent tool calls (#919).
use crate::{
    engine::{Engine, Tree},
    id::{AgentId, CallId},
    site::Site,
    tool::{Allowed, Call, Kind},
    wants::{Act, At},
};

/// Maximum number of tool calls executing concurrently across agents (#919).
pub(super) const MAX_RUNNING: usize = 8;

#[derive(Clone, Debug)]
pub(in crate::drive) struct ActiveCall {
    pub call: Call,
    pub tree: Tree,
    pub writes_tree: bool,
    pub writes_kb: bool,
    pub uncontained: bool,
    pub cancelled: bool,
}

#[derive(Debug, Default)]
pub(in crate::drive) struct Running {
    active: Vec<ActiveCall>,
}

impl Running {
    pub(in crate::drive) fn is_empty(&self) -> bool {
        self.active.is_empty()
    }

    pub(super) fn len(&self) -> usize {
        self.active.len()
    }

    pub(super) fn has_agent(&self, agent: AgentId) -> bool {
        self.active.iter().any(|r| r.call.agent == agent)
    }

    pub(super) fn has_tree_blocker(&self, tree: Tree) -> bool {
        self.active
            .iter()
            .any(|r| r.uncontained || (r.writes_tree && r.tree == tree))
    }

    pub(super) fn can_start(&self, spec: &CallSpec) -> bool {
        if self.active.len() >= MAX_RUNNING {
            return false;
        }
        if spec.is_compose {
            return self.active.is_empty();
        }
        if self.has_agent(spec.agent) {
            return false;
        }
        if spec.uncontained || self.active.iter().any(|r| r.uncontained) {
            return false;
        }
        if spec.writes_tree && self.active.iter().any(|r| r.tree == spec.tree) {
            return false;
        }
        if self
            .active
            .iter()
            .any(|r| r.writes_tree && r.tree == spec.tree)
        {
            return false;
        }
        if spec.writes_kb && self.active.iter().any(|r| r.writes_kb) {
            return false;
        }
        true
    }

    /// Whether a consultation at `site` for an agent in `tree` must wait for
    /// an active writer before reading the tree or KB.
    ///
    /// `MailSend` and `MailDeliver` never wait so operator mail to a running
    /// child queues and renders immediately (#919).
    pub(super) fn blocks_consult(&self, tree: Tree, site: Site) -> bool {
        if matches!(site, Site::MailSend | Site::MailDeliver) {
            return false;
        }
        self.active
            .iter()
            .any(|r| r.uncontained || r.writes_kb || (r.writes_tree && r.tree == tree))
    }

    pub(super) fn any_writer(&self) -> bool {
        self.active
            .iter()
            .any(|r| r.uncontained || r.writes_kb || r.writes_tree)
    }

    pub(super) fn insert(&mut self, active: ActiveCall) {
        self.active.push(active);
    }

    pub(in crate::drive) fn mark_cancelled(&mut self, call: CallId) -> bool {
        if let Some(entry) = self.active.iter_mut().find(|r| r.call.id == call) {
            entry.cancelled = true;
            return true;
        }
        false
    }

    pub(super) fn finish(&mut self, call: CallId) -> Option<ActiveCall> {
        let pos = self.active.iter().position(|r| r.call.id == call)?;
        Some(self.active.remove(pos))
    }
}

pub(super) struct CallSpec {
    pub agent: AgentId,
    pub tree: Tree,
    pub writes_tree: bool,
    pub writes_kb: bool,
    pub uncontained: bool,
    pub is_compose: bool,
}

pub(super) fn classify(call: &Call, allowed: &Allowed, engine: &Engine) -> CallSpec {
    let tree = engine.tree_of(call.agent).unwrap_or(Tree::Shared);
    let uncontained = call.kind == Kind::Shell && allowed.holds(Act::Run, At::Guarded);
    let writes_tree = uncontained
        || matches!(
            call.kind,
            Kind::Write | Kind::Commit | Kind::Worktree | Kind::Push | Kind::Forward
        )
        || (call.kind == Kind::Shell && allowed.may_write);
    let kb_mut = call.kind == Kind::Kb
        && allowed
            .held
            .iter()
            .any(|w| matches!(w.act, Act::Kb | Act::Plan | Act::Gate | Act::Deliver));
    let writes_kb = uncontained || matches!(call.kind, Kind::Deliver | Kind::Publish) || kb_mut;
    CallSpec {
        agent: call.agent,
        tree,
        writes_tree,
        writes_kb,
        uncontained,
        is_compose: call.tool == "compose",
    }
}
