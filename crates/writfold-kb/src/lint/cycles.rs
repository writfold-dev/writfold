//! `use=` cycles among plan templates, found without splicing: a template
//! that includes itself through others, or nests past the kernel's
//! bound, is reported at the `use=` word that closes the cycle.
use super::File;
use super::graph::{Graph, NodeKind};
use crate::defs::Sink;
use writfold_sources::diag::{Diagnostic, Span};

/// Each `use=` edge of a template: the word, and the span that writes it.
fn uses(g: &Graph, node: usize) -> Vec<(&str, Option<Span>)> {
    (g.edges.iter())
        .filter(|e| e.from == node && e.key == "use")
        .map(|e| (e.want.1.as_str(), e.span))
        .collect()
}

fn walk<'a>(g: &'a Graph, all: &[File], stack: &mut Vec<&'a str>, out: &mut Vec<Diagnostic>) {
    let Some(&top) = stack.last() else {
        return;
    };
    let Some(node) = g.find_read(NodeKind::Template, top) else {
        return;
    };
    let Some(f) = all.iter().find(|f| f.shown == g.nodes[node].file) else {
        return;
    };
    for (name, span) in uses(g, node) {
        let path = format!("{} → {name}", stack.join(" → "));
        let why = match (
            stack.contains(&name),
            stack.len() >= writfold_core::plan::MAX_DEPTH,
        ) {
            (true, _) => format!("{name} includes itself: {path}"),
            (_, true) => format!(
                "{} nests deeper than {} levels: {path}",
                stack[0],
                writfold_core::plan::MAX_DEPTH
            ),
            _ => {
                stack.push(name);
                walk(g, all, stack, out);
                stack.pop();
                continue;
            }
        };
        let mut sink = Sink::new(&f.shown, &f.text);
        sink.error("ref.cycle", span, why).label("closes the cycle");
        out.extend(sink.found);
    }
}

/// Every cycle, once per `use=` word that closes it.
pub fn cycles(g: &Graph, all: &[File]) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = Vec::new();
    for n in g
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Template && n.read)
    {
        let mut stack = vec![n.id.as_str()];
        walk(g, all, &mut stack, &mut out);
    }
    let mut kept: Vec<Diagnostic> = Vec::new();
    for d in out {
        if !kept.iter().any(|k| k.file == d.file && k.at == d.at) {
            kept.push(d);
        }
    }
    kept
}
