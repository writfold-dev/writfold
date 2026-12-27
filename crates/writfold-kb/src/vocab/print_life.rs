//! A lifecycle as the page writes it ([`super::print`]): a change a line,
//! from the states nothing leads to and onward, then the marks. The order
//! comes from the states and the changes alone, never from the file's.
//! Tested IO.
use super::Lifecycle;
use super::decl_invariants::Form;
use super::print_words::{missing, name, sayable, set};
use std::collections::{BTreeMap, BTreeSet};

type Change<'a> = (&'a str, &'a str);

/// The states of the changes in reading order: those nothing leads to,
/// then what they reach, breadth first; a ring starts at its first name.
fn reading<'a>(changes: &BTreeSet<Change<'a>>) -> Vec<&'a str> {
    let mut left: BTreeSet<&str> = changes.iter().flat_map(|(a, b)| [*a, *b]).collect();
    let entered: BTreeSet<&str> = changes.iter().map(|c| c.1).collect();
    let mut out: Vec<&str> = left.difference(&entered).copied().collect();
    for state in &out {
        left.remove(state);
    }
    let mut at = 0;
    loop {
        while let Some(&state) = out.get(at) {
            let next = changes.iter().filter(|c| c.0 == state).map(|c| c.1);
            let new: Vec<&str> = next.filter(|b| left.remove(b)).collect();
            out.extend(new);
            at += 1;
        }
        let Some(first) = left.pop_first() else {
            return out;
        };
        out.push(first);
    }
}

/// The words after a change: the gates it needs, and what of `[needs]`
/// is no gate the language can name.
fn needs(life: &Lifecycle, (from, to): Change<'_>) -> (String, Vec<String>) {
    let entries = life
        .needs
        .iter()
        .filter(|n| n.edge.0 == from && n.edge.1 == to);
    let (mut gates, mut lost) = (Vec::new(), Vec::new());
    for entry in entries.flat_map(|n| &n.gates) {
        match entry.strip_prefix("gate:").filter(|id| sayable(id)) {
            Some(id) => gates.push(id),
            None => lost.push(format!("needs {entry:?} on {from} -> {to}")),
        }
    }
    lost.sort_unstable();
    let after = match gates.is_empty() {
        true => String::new(),
        false => format!(" needs gate {}", set(gates, ", ")),
    };
    (after, lost)
}

/// The lines of the changes; a change listed both ways has two.
fn changes(life: &Lifecycle) -> Vec<String> {
    let pairs = |list: &'_ [(String, String)]| -> Vec<(String, String)> { list.to_vec() };
    let clean: BTreeSet<(String, String)> = pairs(&life.edges).into_iter().collect();
    let past: BTreeSet<(String, String)> = pairs(&life.past).into_iter().collect();
    let all: BTreeSet<Change<'_>> = (clean.iter().chain(&past))
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let mut out = Vec::new();
    for state in reading(&all) {
        for &(from, to) in all.iter().filter(|c| c.0 == state) {
            let key = (from.to_owned(), to.to_owned());
            let (after, lost) = needs(life, (from, to));
            out.extend(lost.iter().map(|l| format!("  {}", missing(l))));
            let line = format!("  {} -> {}", name(from), name(to));
            if clean.contains(&key) {
                out.push(format!("{line}{after}"));
            }
            if past.contains(&key) {
                out.push(format!("{line} after the fact{after}"));
            }
        }
    }
    let stray = life
        .needs
        .iter()
        .filter(|n| !all.contains(&(n.edge.0.as_str(), n.edge.1.as_str())));
    let mut stray: Vec<String> = stray
        .map(|n| format!("needs on {} -> {}, which is no change", n.edge.0, n.edge.1))
        .collect();
    stray.sort_unstable();
    out.extend(stray.iter().map(|l| format!("  {}", missing(l))));
    out
}

/// `state`, `final`, `never`, `through` and the two `reach` lines.
fn marks(life: &Lifecycle) -> Vec<String> {
    let named: BTreeSet<&str> = (life.edges.iter().chain(&life.past))
        .flat_map(|(a, b)| [a.as_str(), b.as_str()])
        .collect();
    let alone = life
        .states
        .iter()
        .map(String::as_str)
        .filter(|s| !named.contains(s));
    let alone: Vec<&str> = alone.collect();
    let mut out = Vec::new();
    if !alone.is_empty() {
        out.push(format!("  state {}", set(alone, ", ")));
    }
    if !life.finals.is_empty() {
        out.push(format!(
            "  final {}",
            set(life.finals.iter().map(String::as_str), ", ")
        ));
    }
    let (mut never, mut through) = (BTreeMap::new(), BTreeMap::new());
    let (mut every, mut from) = (false, Vec::new());
    for invariant in &life.invariants {
        match &invariant.form {
            Form::Never(a, b) => {
                never.insert((a, b), format!("  never {} -> {}", name(a), name(b)));
            }
            Form::Through(a, b, z) => {
                let line = format!("  through {}: {} -> {}", name(z), name(a), name(b));
                through.insert((a, b, z), line);
            }
            Form::ReachesFinal(None) => every = true,
            Form::ReachesFinal(Some(state)) => from.push(state.as_str()),
        }
    }
    out.extend(never.into_values());
    out.extend(through.into_values());
    if every {
        out.push("  all reach final".to_owned());
    }
    if !from.is_empty() {
        out.push(format!("  reach final from {}", set(from, ", ")));
    }
    out
}

/// One lifecycle's declaration.
pub fn lifecycle(qname: &str, life: &Lifecycle) -> String {
    let mut body = changes(life);
    let marks = marks(life);
    if !body.is_empty() && !marks.is_empty() {
        body.push(String::new());
    }
    body.extend(marks);
    match body.is_empty() {
        true => format!("lifecycle {} {{ }}", name(qname)),
        false => format!("lifecycle {} {{\n{}\n}}", name(qname), body.join("\n")),
    }
}
