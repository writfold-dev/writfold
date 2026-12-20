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
    /// The node kind of a tool, skill or profile.
    pub fn of(kind: crate::agents::DefKind) -> NodeKind {
        match kind {
            crate::agents::DefKind::Tool => NodeKind::Tool,
            crate::agents::DefKind::Skill => NodeKind::Skill,
            crate::agents::DefKind::Agent => NodeKind::Agent,
        }
    }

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
    /// `false`: the file exists but did not parse. The name is defined and
    /// nothing else about it is known.
    pub read: bool,
    /// `called_by = "person"`: a person starts it.
    pub person: bool,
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
    /// The bytes of the file `at` points into.
    pub span: Option<Span>,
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
    /// The kinds with a file among `unread`.
    pub unread_kinds: Vec<NodeKind>,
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
        let defs = crate::agents::refs::read(all);
        Graph::build_from(all, handoff, &defs)
    }

    /// [`Graph::build`] over definitions already read.
    pub fn build_from(all: &[File], handoff: &Handoff, defs: &[crate::agents::Def]) -> Graph {
        let mut graph = Graph::default();
        graph_edges::nodes(&mut graph, all, handoff, defs);
        let raws = graph_edges::raws(&graph, all, handoff, defs);
        for raw in raws {
            graph.resolve(raw);
        }
        graph
    }

    /// The first node of `kind` named `id`, read or not.
    pub fn find(&self, kind: NodeKind, id: &str) -> Option<usize> {
        (self.nodes.iter()).position(|n| n.kind == kind && n.id == id)
    }

    /// The first node of `kind` named `id` whose file was read.
    pub fn find_read(&self, kind: NodeKind, id: &str) -> Option<usize> {
        (self.nodes.iter()).position(|n| n.kind == kind && n.id == id && n.read)
    }

    /// Whether a file of `kind` named `id` exists and was not read.
    pub fn unreadable(&self, kind: NodeKind, id: &str) -> bool {
        (self.nodes.iter()).any(|n| n.kind == kind && n.id == id && !n.read)
    }

    /// The ids of `kind`, each once, in the order the files were read.
    pub fn ids(&self, kind: NodeKind) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for n in self.nodes.iter().filter(|n| n.kind == kind) {
            if !out.contains(&n.id.as_str()) {
                out.push(&n.id);
            }
        }
        out
    }

    /// What a reference to a tool, skill or agent profile finds: the
    /// kernel's fact ([`writfold_core::compose::RefFact`]).
    pub fn fact(&self, kind: NodeKind, id: &str) -> writfold_core::compose::RefFact {
        use writfold_core::compose::RefFact;
        let defs = [NodeKind::Tool, NodeKind::Skill, NodeKind::Agent];
        let same = (self.nodes.iter())
            .filter(|n| n.kind == kind && n.id == id && n.read)
            .count();
        let broken = self.unreadable(kind, id);
        match (same, broken) {
            (1, false) => RefFact::Found,
            (0, false) => {
                let other = (self.nodes.iter()).any(|n| defs.contains(&n.kind) && n.id == id);
                match other {
                    true => RefFact::WrongKind,
                    false => RefFact::Missing,
                }
            }
            (0, true) => RefFact::Missing,
            _ => RefFact::Twice,
        }
    }

    /// A file of `kind` that could not be read.
    pub(super) fn miss(&mut self, kind: NodeKind, file: &str, stem: &str) {
        self.unread.push(file.to_owned());
        if !self.unread_kinds.contains(&kind) {
            self.unread_kinds.push(kind);
        }
        if !stem.is_empty() {
            self.nodes.push(Node {
                kind,
                id: stem.to_owned(),
                file: file.to_owned(),
                candidate: false,
                read: false,
                person: false,
            });
        }
    }

    /// Whether every file that could have named something was read: pass
    /// it as `whole` to `writfold_core::account::search`.
    pub fn whole(&self) -> bool {
        self.unread.is_empty()
    }

    /// Whether every file that could define a `kind` was read.
    pub fn whole_of(&self, kind: NodeKind) -> bool {
        !self.unread_kinds.contains(&kind)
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
            span,
        } = raw;
        let (targets, whole, kind, id) = match want {
            Want::One(kind, id) => (self.find(kind, &id).into_iter().collect(), false, kind, id),
            Want::AllGates => (
                self.indexes(|n| n.kind == NodeKind::Gate && n.read && !n.candidate),
                true,
                NodeKind::Gate,
                "gates.met".to_owned(),
            ),
            Want::AllModes => (
                self.indexes(|n| n.kind == NodeKind::Mode && n.read),
                true,
                NodeKind::Mode,
                "delivery.ready".to_owned(),
            ),
            Want::Glob(kind, pattern) => {
                let hit = |n: &Node| {
                    n.kind == kind && n.read && writfold_core::scope::glob(&pattern, &n.id)
                };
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
                span,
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
