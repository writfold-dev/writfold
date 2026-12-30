//! The invariants of a lifecycle judged (#297, `Calculus.Invariant`): each
//! `[invariants]` entry names states of the lifecycle (`ref.undefined`
//! when one is not), and holds or is broken by a sequence of the written
//! changes. The decision is `writfold_core::invariant` over the changes of
//! `edges` and `past`; a broken invariant is an error at its line
//! (`value.conflict`) that prints a path as witness. The path is found
//! here, by a breadth-first search, and checked by `walk::chain` before it
//! is printed: tested IO around the proved verdict. A lifecycle that did
//! not read is not judged, so it gives no verdict.
use super::Lifecycle;
use super::decl_invariants::{Form, Invariant};
use crate::defs::Sink;
use writfold_core::invariant::{can_finish, no_path, passes_via, reach};
use writfold_core::walk::chain;
use writfold_sources::diag::Severity;
use writfold_sources::diag::suggest::{did_you_mean, suggest};

/// The written changes of a lifecycle as numbers: the states by place.
struct Graph {
    n: usize,
    from: Vec<usize>,
    to: Vec<usize>,
    finals: Vec<bool>,
}

impl Graph {
    fn of(l: &Lifecycle) -> Self {
        let place = |w: &str| l.states.iter().position(|s| s == w);
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for (a, b) in l.edges.iter().chain(&l.past) {
            if let Some(p) = place(a).zip(place(b))
                && !pairs.contains(&p)
            {
                pairs.push(p);
            }
        }
        Graph {
            n: l.states.len(),
            from: pairs.iter().map(|p| p.0).collect(),
            to: pairs.iter().map(|p| p.1).collect(),
            finals: l.states.iter().map(|s| l.finals.contains(s)).collect(),
        }
    }

    fn pairs(&self) -> Vec<(usize, usize)> {
        self.from
            .iter()
            .copied()
            .zip(self.to.iter().copied())
            .collect()
    }

    /// A shortest path from `a` to `b` that never visits `avoid` (a place
    /// outside the states avoids none), as the places it visits; checked
    /// as a path before it is returned.
    fn path(&self, a: usize, b: usize, avoid: usize) -> Option<Vec<usize>> {
        let mut parent: Vec<Option<usize>> = vec![None; self.n];
        let mut seen = vec![false; self.n];
        *seen.get_mut(a)? = true;
        let mut queue = vec![a];
        let mut at = 0;
        while let Some(&x) = queue.get(at) {
            at += 1;
            for (&f, &t) in self.from.iter().zip(&self.to) {
                if f == x && t != avoid && !seen.get(t).copied().unwrap_or(true) {
                    seen[t] = true;
                    parent[t] = Some(x);
                    queue.push(t);
                }
            }
        }
        let mut path = vec![b];
        let mut last = b;
        while last != a {
            last = parent.get(last).copied().flatten()?;
            path.push(last);
        }
        path.reverse();
        let ok = chain(&self.pairs(), a, path.get(1..)?, b) && !path.contains(&avoid);
        ok.then_some(path)
    }
}

pub(super) fn invariants(s: &mut Sink<'_>, l: &Lifecycle) {
    let graph = Graph::of(l);
    for inv in &l.invariants {
        if named(s, l, inv) {
            judge(s, l, &graph, inv);
        }
    }
}

/// Whether every state the invariant names is the lifecycle's; each one
/// that is not is `ref.undefined`.
fn named(s: &mut Sink<'_>, l: &Lifecycle, inv: &Invariant) -> bool {
    let choices: Vec<&str> = l.states.iter().map(String::as_str).collect();
    let mut fine = true;
    for state in inv.form.states() {
        if l.states.iter().any(|x| x == state) {
            continue;
        }
        let why = format!(
            "invariant {} names {state:?}, which is not in `states`",
            inv.form.shown()
        );
        let d = s.push(Severity::Error, "ref.undefined", Some(inv.span), why);
        d.label = "names no state".into();
        d.help = did_you_mean(&suggest(state, &choices), '"');
        fine = false;
    }
    fine
}

fn place(l: &Lifecycle, state: &str) -> usize {
    l.states
        .iter()
        .position(|x| x == state)
        .unwrap_or(l.states.len())
}

fn judge(s: &mut Sink<'_>, l: &Lifecycle, g: &Graph, inv: &Invariant) {
    match &inv.form {
        Form::Never(a, b) => {
            let (a, b) = (place(l, a), place(l, b));
            if !no_path(&g.from, &g.to, g.n, a, b) {
                broken(s, l, inv, g.path(a, b, g.n));
            }
        }
        Form::Through(a, b, z) => {
            let (a, b, z) = (place(l, a), place(l, b), place(l, z));
            if !passes_via(&g.from, &g.to, g.n, a, b, z) {
                broken(s, l, inv, g.path(a, b, z));
            }
        }
        Form::ReachesFinal(one) => stuck(s, l, g, inv, one.as_deref()),
    }
}

fn broken(s: &mut Sink<'_>, l: &Lifecycle, inv: &Invariant, path: Option<Vec<usize>>) {
    let shown = inv.form.shown();
    let (why, help) = match path {
        Some(path) => {
            let words: Vec<&str> = path
                .iter()
                .filter_map(|&p| l.states.get(p))
                .map(String::as_str)
                .collect();
            (
                format!("{} breaks {shown}", words.join(" -> ")),
                "remove an edge of that path, or take the invariant out".to_owned(),
            )
        }
        None => (
            format!("a path of written changes breaks {shown}"),
            "remove an edge on the path, or take the invariant out".to_owned(),
        ),
    };
    let d = s.push(Severity::Error, "value.conflict", Some(inv.span), why);
    d.label = "broken by the lifecycle's edges".into();
    d.help = Some(help);
}

/// `reaches_final`: the states, `one` or every one, from which no final
/// state can be reached.
fn stuck(s: &mut Sink<'_>, l: &Lifecycle, g: &Graph, inv: &Invariant, one: Option<&str>) {
    let mut cut: Vec<&str> = Vec::new();
    for (at, state) in l.states.iter().enumerate() {
        if one.is_some_and(|w| w != state) {
            continue;
        }
        if !can_finish(&g.from, &g.to, &g.finals, g.n, at) {
            cut.push(state);
        }
    }
    let Some(first) = cut.first().copied() else {
        return;
    };
    let named: Vec<String> = cut.iter().map(|w| format!("{w:?}")).collect();
    let why = format!(
        "{} is broken: no final state can be reached from {}",
        inv.form.shown(),
        named.join(", ")
    );
    let d = s.push(Severity::Error, "value.conflict", Some(inv.span), why);
    d.label = "a record that reaches it never finishes".into();
    let reached = reach(&g.from, &g.to, g.n, place(l, first), g.n);
    let others: Vec<&str> = l
        .states
        .iter()
        .zip(&reached)
        .filter(|(w, r)| **r && *w != first)
        .map(|(w, _)| w.as_str())
        .collect();
    d.help = Some(if others.is_empty() {
        format!("{first:?} has no edge out; add an edge to a final state, or make it final")
    } else {
        format!(
            "from {first:?} only {} can be reached; add an edge to a final state",
            others.join(", ")
        )
    });
}
