//! A question of the view (#358, `agent view --from NODE --rel REL [--to
//! NODE]`): which ends do the node's edges of that relation reach, is there
//! one, and is a named one among them.
//!
//! The answer is `out:R`, decided by [`writfold_core::instance::interpret`],
//! the one judgment `find --where`'s `out:R` reads (#357), over the view's
//! edges; `Calculus.Execution.ask` and `askTo` are what it says
//! (`Writfold/Conform/Execution.lean`, `execution_ask_implements`). This
//! module gathers what the kernel is handed and is tested, not proved: each
//! node and relation a position (distinct names, distinct positions), each
//! edge a link that is never closed with its lifecycle told, a target that
//! did not resolve `Missing`, and the scope told whole only when every root
//! of it was read and nothing in it is left over. A named end is
//! `account::search` over the same ends.
use super::{Edge, Target, View};
use crate::error::{KbError, Result};
use std::collections::HashMap;
use writfold_core::account::search;
use writfold_core::guard::Fact;
use writfold_core::instance::{self, Endpoint, Link, Told};

/// The relations a question may name: the view's, and `called`, which
/// nothing in the view reads (#146).
pub const RELATIONS: [&str; 20] = [
    "includes",
    "grants",
    "requires",
    "names-plan",
    "needs",
    "has-step",
    "owes",
    "uses",
    "instance-of",
    "premise",
    "prepared-for",
    "at-step",
    "used",
    "reports",
    "of-mode",
    "checks",
    "states",
    "stands-on",
    "reflection",
    "called",
];

/// The node kinds read from the definition roots.
const DEFINITIONS: [&str; 7] = [
    "tool",
    "skill",
    "agent",
    "template",
    "template-step",
    "gate",
    "delivery-mode",
];

/// What was asked.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Question {
    pub from: String,
    pub rel: String,
    pub to: Option<String>,
}

/// The answer: the scope, whether it was told whole, the edges of each end
/// in the kernel's order (only the named one's, when one is named), `out:R`, the named end's answer, and what keeps
/// the ends from being whole.
#[derive(Clone, Debug)]
pub struct Answer<'a> {
    pub scope: &'static str,
    pub ends: Vec<&'a Edge>,
    pub whole: bool,
    pub out: Fact,
    pub to: Option<Fact>,
    pub left: Vec<(String, String)>,
}

impl Answer<'_> {
    /// The answer to the question asked: about the named end, else `out:R`.
    pub fn answer(&self) -> Fact {
        self.to.unwrap_or(self.out)
    }
}

/// The scope a question about `from` over `rel` is answered in.
pub fn scope(from: &str, rel: &str) -> &'static str {
    let kind = from.split(':').next().unwrap_or_default();
    match (rel, DEFINITIONS.contains(&kind)) {
        ("called", _) => "calls",
        (_, true) => "definitions",
        (_, false) => "run",
    }
}

/// Positions for names: distinct names, distinct positions.
#[derive(Default)]
struct Names(HashMap<String, usize>);

impl Names {
    fn at(&mut self, name: &str) -> usize {
        let next = self.0.len();
        *self.0.entry(name.to_owned()).or_insert(next)
    }
}

/// What is left over in a scope: each root not read and each thing named.
fn left_in(view: &View, scope: &str) -> Vec<(String, String)> {
    let roots = (view.roots.iter()).filter(|r| r.scope == scope && r.read != super::Read::Read);
    let roots = roots.map(|r| (r.root.clone(), r.read.word().to_owned()));
    let left = (view.left.iter()).filter(|l| l.scope == scope);
    roots
        .chain(left.map(|l| (l.what.clone(), l.why.clone())))
        .collect()
}

/// Answer `q` over `view`.
pub fn ask<'a>(view: &'a View, q: &Question) -> Result<Answer<'a>> {
    if !RELATIONS.contains(&q.rel.as_str()) {
        return Err(KbError::Usage(format!(
            "--rel {}: not a relation of the view ({})",
            q.rel,
            RELATIONS.join(", ")
        )));
    }
    let scope = scope(&q.from, &q.rel);
    let mut left = left_in(view, scope);
    let (mut nodes, mut rels) = (Names::default(), Names::default());
    let links: Vec<Link> = (view.edges.iter())
        .map(|e| Link {
            rel: rels.at(e.rel),
            from: Endpoint::One(nodes.at(&e.from)),
            to: match e.target {
                Target::Resolved => Endpoint::One(nodes.at(&e.to)),
                Target::Unresolved | Target::Ambiguous => Endpoint::Missing,
            },
            closed: false,
            last: false,
        })
        .collect();
    let told = Told {
        whole: left.is_empty(),
        lifecycle: true,
    };
    let (s, rel) = (nodes.at(&q.from), rels.at(&q.rel));
    let got = instance::interpret(&links, &[], s, rel, None, told);
    let to =
        (q.to.as_deref()).map(|t| search(got.ends.whole, got.ends.ends.contains(&nodes.at(t))));
    let names: HashMap<usize, &str> = (nodes.0.iter()).map(|(n, p)| (*p, n.as_str())).collect();
    let mine = |e: &&Edge| e.from == q.from && e.rel == q.rel;
    let named = |n: &&&str| q.to.as_deref().is_none_or(|t| **n == t);
    let ends = (got.ends.ends.iter())
        .filter_map(|p| names.get(p))
        .filter(named)
        .filter_map(|n| {
            (view.edges.iter())
                .filter(mine)
                .find(|e| e.to == *n && e.target == Target::Resolved)
        })
        .collect();
    let open = (view.edges.iter())
        .filter(mine)
        .filter(|e| e.target != Target::Resolved);
    left.extend(open.map(|e| {
        (
            format!("{} {} {}", e.from, e.rel, e.to),
            e.target.word().to_owned(),
        )
    }));
    Ok(Answer {
        scope,
        ends,
        whole: got.ends.whole,
        out: got.out,
        to,
        left,
    })
}
