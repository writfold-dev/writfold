//! The passes over a lifecycle (#291): a state no change reaches from the
//! first state, a state that is not final and has no way out (both
//! warnings), an edge written in both `edges` and `past` (a warning: it
//! is taken either way), and a `[needs]` key that is no edge of the
//! lifecycle (an error).
use super::Lifecycle;
use crate::defs::Sink;
use writfold_sources::diag::Severity;
use writfold_sources::diag::suggest::{did_you_mean, suggest};

type Edge = (String, String);

pub(super) fn lifecycle(s: &mut Sink<'_>, l: &Lifecycle) {
    let all: Vec<&Edge> = l.edges.iter().chain(&l.past).collect();
    reach(s, l, &all);
    both(s, l);
    super::sema_invariant::invariants(s, l);
}

/// The states reachable from the first, over `edges` and `past`.
fn reachable<'a>(l: &'a Lifecycle, all: &[&'a Edge]) -> Vec<&'a str> {
    let mut seen: Vec<&str> = l.states.first().map(String::as_str).into_iter().collect();
    let mut at = 0;
    while let Some(from) = seen.get(at).copied() {
        at += 1;
        for (_, to) in all.iter().filter(|(f, _)| f == from) {
            if !seen.contains(&to.as_str()) {
                seen.push(to);
            }
        }
    }
    seen
}

fn reach(s: &mut Sink<'_>, l: &Lifecycle, all: &[&Edge]) {
    let seen = reachable(l, all);
    let first = l.states.first().map_or("", String::as_str);
    for (state, span) in l.states.iter().zip(&l.states_at) {
        if !seen.contains(&state.as_str()) {
            let why = format!("state {state:?} is never reached from {first:?}, the first state");
            let d = s.push(Severity::Warning, "value.unreachable", Some(*span), why);
            d.label = "no edge leads here".into();
            d.help = Some(format!(
                "add an edge into it, such as \"{first} -> {state}\", or remove the state"
            ));
        }
        let leaves = all.iter().any(|(f, _)| f == state);
        if !leaves && !l.finals.contains(state) {
            let why = format!("state {state:?} has no way out and is not final");
            let d = s.push(Severity::Warning, "value.no-exit", Some(*span), why);
            d.label = "a record that reaches it stays there".into();
            d.help = Some(format!(
                "add an edge out of it, or write {state:?} in `final`"
            ));
        }
    }
}

/// An edge in `past` that `edges` lists too.
fn both(s: &mut Sink<'_>, l: &Lifecycle) {
    for (edge, span) in l.past.iter().zip(&l.past_at) {
        if l.edges.contains(edge) {
            let text = format!("{} -> {}", edge.0, edge.1);
            let why = format!("edge {text:?} is in `past` and in `edges`");
            let d = s.push(Severity::Warning, "value.twice", Some(*span), why);
            d.label = "taken either way".into();
            d.help = Some("remove it from `past`".into());
        }
    }
}

/// A `[needs]` key that is in neither `edges` nor `past`, as the
/// checker found it (`not_edge`).
pub(super) fn needs(s: &mut Sink<'_>, l: &Lifecycle, not_edge: &dyn Fn(&str, &str) -> bool) {
    let mut known: Vec<String> = l
        .edges
        .iter()
        .chain(&l.past)
        .map(|(a, b)| format!("{a} -> {b}"))
        .collect();
    known.sort();
    known.dedup();
    let choices: Vec<&str> = known.iter().map(String::as_str).collect();
    for n in &l.needs {
        if !not_edge(&n.edge.0, &n.edge.1) {
            continue;
        }
        let why = format!(
            "`[needs]` key {:?} is not an edge of this lifecycle",
            n.key.value
        );
        let d = s.push(Severity::Error, "ref.undefined", Some(n.key.span), why);
        d.label = "in neither `edges` nor `past`".into();
        let text = format!("{} -> {}", n.edge.0, n.edge.1);
        d.help = did_you_mean(&suggest(&text, &choices), '"')
            .or_else(|| Some(format!("add {text:?} to `edges`, or remove this entry")));
    }
}
