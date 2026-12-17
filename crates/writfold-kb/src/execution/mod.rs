//! The execution view (#332, RFC 2026-12-02-execution-vocabulary-view,
//! first slice): Writfold's own tools, skills, agent profiles, plan
//! templates and their steps, gates and delivery modes, and one run's
//! instantiated steps, invocations, candidates, receipts, statements,
//! premises and reflection, as one finite typed normal form
//! (`writfold-execution-view/1`, [`json`]).
//!
//! Derived and never written: it is built from the definitions and records
//! that already exist, through the readers and judgments that already read
//! them ([`defs`], [`plan`], [`records`]), and a rebuild reads the same.
//! `writfold kb agent view` prints it and answers one question of it
//! ([`verb`], [`ask`]; #358, the RFC's 4 December amendment).
//!
//! What it may say is the calculus's (`proofs/Calculus/Execution.lean`):
//! every edge has a source (a file and key, or a record's path); a
//! reference that does not resolve stays an edge, unresolved or ambiguous,
//! and is named in the remainder; "no such edge" needs the whole scope
//! ([`View::any`], law U through the proved `account::whole` and
//! `account::search`); and an edge keeps the class of its source (law P):
//! a declaration carries no standing, an observation (at most reported)
//! is shown with none, and the only standings shown are those
//! `plan::judge` gave, copied.
pub mod ask;
pub mod defs;
pub mod json;
mod plan;
mod records;
mod standing;
mod template;
pub mod verb;
mod words;

pub use words::{Class, Read, Target};

use crate::error::Result;
use crate::session::Session;
use crate::workspace::GitTool;
use std::path::Path;
use writfold_core::account::{Member, search, whole};
use writfold_core::guard::Fact;

/// The normal form's schema name.
pub const SCHEMA: &str = "writfold-execution-view/1";

/// The scopes a view accounts for: the definition roots, the run, and the
/// tool calls a worker made, which nothing in this slice reads (#146).
pub const SCOPES: [&str; 3] = ["definitions", "run", "calls"];

/// One root of one scope.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Root {
    pub scope: &'static str,
    pub root: String,
    pub read: Read,
}

/// One node: a typed identity, its root, where it is read and the
/// content identity of those bytes.
#[derive(Clone, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub struct Node {
    pub id: String,
    pub kind: &'static str,
    pub root: String,
    pub path: String,
    pub revision: Option<String>,
    /// A tool declaration. Not a judgment, constraint or observed call.
    pub contract: Option<crate::agents::contract::Contract>,
    /// A folded step's state, as the plan's events give it.
    pub state: Option<String>,
    /// An existing judgment copied: a profile's closure (`admitted` with
    /// its digest, or `refused` with why), or each gate a judged step owes
    /// with its standing from `plan::judge`.
    pub judgment: Vec<(String, String)>,
}

/// One edge: its source witness, its relation, its target or why it has
/// none, and the class of its evidence.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Edge {
    pub from: String,
    pub rel: &'static str,
    pub to: String,
    pub target: Target,
    pub source: String,
    pub class: Class,
    /// A standing copied from `plan::judge`, on a record that stands.
    pub standing: Option<String>,
    /// The revision the source pins, when it pins one.
    pub revision: Option<String>,
}

impl Edge {
    /// The scope an edge is read in: a run's records, else the definitions.
    pub fn scope(&self) -> &'static str {
        match self.source.starts_with("runs/") {
            true => "run",
            false => "definitions",
        }
    }
}

/// One thing left over: in which scope, what, and why.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Left {
    pub scope: &'static str,
    pub what: String,
    pub why: String,
}

/// The view: its roots, the run it read, its nodes, edges and remainder.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct View {
    pub roots: Vec<Root>,
    pub run: Option<String>,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub left: Vec<Left>,
}

impl View {
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// The scope's account: each root read is judged, any other is left
    /// over, and so is each edge of the scope that did not resolve and
    /// each thing named in its remainder.
    pub fn members(&self, scope: &str) -> Vec<Member> {
        let roots = (self.roots.iter()).filter(|r| r.scope == scope);
        let roots = roots.map(|r| match r.read {
            Read::Read => Member::Judged,
            Read::Unread | Read::Missing => Member::Remainder,
        });
        let open =
            (self.edges.iter()).filter(|e| e.scope() == scope && e.target != Target::Resolved);
        let left = (self.left.iter()).filter(|l| l.scope == scope);
        let rest = open
            .map(|_| Member::Remainder)
            .chain(left.map(|_| Member::Remainder));
        roots.chain(rest).collect()
    }

    /// Whether nothing in the scope is left over (law U).
    pub fn whole(&self, scope: &str) -> bool {
        whole(&self.members(scope))
    }

    /// "Is there such an edge" over a scope: a resolved edge that matches
    /// is a witness; "none" needs the whole scope (law U).
    pub fn any(&self, scope: &str, matches: impl Fn(&Edge) -> bool) -> Fact {
        let found = (self.edges.iter()).any(|e| e.target == Target::Resolved && matches(e));
        search(self.whole(scope), found)
    }

    /// Sorted and without repeats, so the same inputs give the same view.
    fn finish(mut self) -> Self {
        self.nodes.sort();
        self.nodes.dedup_by(|a, b| a.id == b.id);
        self.roots.sort();
        self.roots.dedup();
        self.edges.sort();
        self.edges.dedup();
        self.left.sort();
        self.left.dedup();
        self
    }
}

/// The view over the KB at `request`'s, for the run named (else the
/// current one), with the repository at `repo` (else the one enclosing the
/// working directory) as the second definition root.
pub fn build(request: &crate::Request, run: Option<&str>, repo: Option<&Path>) -> Result<View> {
    let ws = crate::workspace::discover(request.kb.as_deref(), &request.cwd)?;
    let tool = match &ws.repo {
        Some(_) => Some(GitTool::locate()?),
        None => None,
    };
    let now = request.now.unwrap_or_else(crate::time::now);
    let session = Session::open(&ws, tool.as_ref(), false, now)?;
    let mut view = View::default();
    let loaded = plan::open(&session, run, repo, &request.cwd, &mut view);
    let top = match loaded.as_ref().and_then(|l| l.subject.as_ref()) {
        Some(s) => Some((s.top.clone(), s.name.clone())),
        None => defs::repository(&ws.root, &request.cwd, repo, &mut view),
    };
    let d = defs::read(&ws.root, top.as_ref(), &mut view);
    if let Some(loaded) = &loaded {
        plan::read(&session, loaded, &d, &mut view)?;
        records::read(&ws.root, loaded, &d, &mut view);
    }
    view.roots.push(Root {
        scope: "calls",
        root: "observed-calls".into(),
        read: Read::Unread,
    });
    Ok(view.finish())
}
