//! The definition graph (#766): one reading of what names what among the
//! definitions `kb lint` read. Nodes are definitions (tool, skill, agent
//! profile, gate, delivery mode, guard rule, plan template, the run
//! policy, `handoff.toml`, a route of the delivery guard); an edge is a
//! name, with the file, line and column that holds it and its kind
//! ([`Via::Key`] now, [`Via::Text`] with #749).
//!
//! The words that name a whole kind are edges too: `gates.met` to every
//! gate whose subject is a repository, `delivery.ready` with no mode to
//! every mode, a `spawns` pattern to each profile it takes.
//!
//! The graph says which files it could not read ([`Graph::unread`]), so a
//! caller passes [`Graph::whole`] to `account::search` and never claims
//! "nothing names it" from a partial reading. Reading is tested; the
//! traversal ([`super::graph_reach`]) is compared with a reference search.
use super::graph_edges::{self, Raw, Want};
use super::lint::File;
use writfold_core::diag::Span;

/// What a node is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NodeKind {
    Tool,
    Skill,
    Agent,
    Gate,
    Mode,
    Rule,
    Template,
    /// `required.toml`: the templates every plan owes.
    Required,
    RunPolicy,
    Handoff,
    Route,
}

impl NodeKind {
    /// The word a row or a message calls it.
    pub fn word(self) -> &'static str {
        match self {
            NodeKind::Tool => "tool",
            NodeKind::Skill => "skill",
            NodeKind::Agent => "agent",
            NodeKind::Gate => "gate",
            NodeKind::Mode => "mode",
            NodeKind::Rule => "rule",
            NodeKind::Template => "template",
            NodeKind::Required => "required",
            NodeKind::RunPolicy => "run-policy",
            NodeKind::Handoff => "handoff",
            NodeKind::Route => "route",
        }
    }

    /// Whether a site or a person starts from it: rules, templates, the
    /// run policy, `handoff.toml` and the delivery guard's routes.
    pub fn starts(self) -> bool {
        matches!(
            self,
            NodeKind::Rule
                | NodeKind::Template
                | NodeKind::Required
                | NodeKind::RunPolicy
                | NodeKind::Handoff
                | NodeKind::Route
        )
    }
}

/// One definition.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Node {
    pub kind: NodeKind,
    pub id: String,
    /// The file as rows show it; `built-in` for a mode without one.
    pub file: String,
    /// A gate that judges delivery candidates, not a repository.
    pub candidate: bool,
}

/// How a name is written.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Via {
    /// In a key of a definition file.
    Key,
    /// In instruction text (#749).
    Text,
}

/// Where a reference is written.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Place {
    pub file: String,
    pub line: u32,
    pub col: u32,
}

/// One name.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Edge {
    pub from: usize,
    /// The definition it names; `None` when nothing is defined by that name.
    pub to: Option<usize>,
    /// What was written: the kind and the id (or pattern).
    pub want: (NodeKind, String),
    pub key: &'static str,
    pub via: Via,
    pub at: Place,
    /// A word that names a whole kind (`gates.met`, a `spawns` pattern).
    pub whole: bool,
}

/// What the graph holds.
#[derive(Clone, Debug, Default)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// Files that did not parse or could not be read: their names are not
    /// in the graph.
    pub unread: Vec<String>,
}

/// `handoff.toml` as the caller found it.
#[derive(Clone, Debug)]
pub enum Handoff {
    Absent,
    Text(String),
    Unreadable,
}

/// The file `handoff.toml`, as rows show it.
pub const HANDOFF: &str = crate::handoff::policy::FILE;

/// The line and column of `span` in `text`.
pub(super) fn place(file: &str, text: &str, span: Option<Span>) -> Place {
    let at = span.map(|s| writfold_core::diag::lines::LineIndex::new(text).at(text, s));
    Place {
        file: file.to_owned(),
        line: at.map_or(1, |a| a.line),
        col: at.map_or(1, |a| a.col),
    }
}

impl Graph {
    /// The graph of the files `kb lint` read and the KB root's `handoff.toml`.
    pub fn build(all: &[File], handoff: &Handoff) -> Graph {
        let mut graph = Graph::default();
        graph_edges::nodes(&mut graph, all, handoff);
        let raws = graph_edges::raws(&graph, all, handoff);
        for raw in raws {
            graph.resolve(raw);
        }
        graph
    }

    /// The node of `kind` named `id`, the first one read.
    pub fn find(&self, kind: NodeKind, id: &str) -> Option<usize> {
        (self.nodes.iter()).position(|n| n.kind == kind && n.id == id)
    }

    /// Whether every file that could have named something was read: pass
    /// it as `whole` to `writfold_core::account::search`.
    pub fn whole(&self) -> bool {
        self.unread.is_empty()
    }

    /// The edges that name `to`.
    pub fn named_by(&self, to: usize) -> impl Iterator<Item = &Edge> {
        self.edges.iter().filter(move |e| e.to == Some(to))
    }

    /// The edges whose name nothing defines.
    pub fn unresolved(&self) -> impl Iterator<Item = &Edge> {
        self.edges.iter().filter(|e| e.to.is_none())
    }

    fn resolve(&mut self, raw: Raw) {
        let Raw {
            from,
            want,
            key,
            via,
            at,
        } = raw;
        let (targets, whole, kind, id) = match want {
            Want::One(kind, id) => (self.find(kind, &id).into_iter().collect(), false, kind, id),
            Want::AllGates => (
                self.indexes(|n| n.kind == NodeKind::Gate && !n.candidate),
                true,
                NodeKind::Gate,
                "gates.met".to_owned(),
            ),
            Want::AllModes => (
                self.indexes(|n| n.kind == NodeKind::Mode),
                true,
                NodeKind::Mode,
                "delivery.ready".to_owned(),
            ),
            Want::Glob(kind, pattern) => {
                let hit = |n: &Node| n.kind == kind && writfold_core::scope::glob(&pattern, &n.id);
                (self.indexes(hit), true, kind, pattern)
            }
        };
        let found: Vec<Option<usize>> = match targets.is_empty() && !whole {
            true => vec![None],
            false => targets.into_iter().map(Some).collect(),
        };
        for to in found {
            let want = (kind, id.clone());
            let at = at.clone();
            self.edges.push(Edge {
                from,
                to,
                want,
                key,
                via,
                at,
                whole,
            });
        }
    }

    fn indexes(&self, keep: impl Fn(&Node) -> bool) -> Vec<usize> {
        (self.nodes.iter().enumerate())
            .filter(|(_, n)| keep(n))
            .map(|(i, _)| i)
            .collect()
    }

    /// The nodes a site or a person starts from.
    pub fn starts(&self) -> Vec<usize> {
        self.indexes(|n| n.kind.starts())
    }

    /// The resolved edges as pairs, for [`writfold_core::walk::chain`].
    pub fn pairs(&self) -> Vec<(usize, usize)> {
        (self.edges.iter())
            .filter_map(|e| e.to.map(|to| (e.from, to)))
            .collect()
    }
}
