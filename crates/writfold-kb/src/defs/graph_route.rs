//! The edges a delivery route draws in the definition graph (its mode).
//! Split from [`super::graph_edges`] to keep that module within its budget.
use super::graph::{Graph, NodeKind};
use super::graph_edges::{Out, Want, routes_of};
use super::lint::File;
use writfold_core::diag::Span;

pub(super) fn route_raws(g: &Graph, f: &File, out: &mut Out) {
    for route in routes_of(f) {
        let from = (g.nodes.iter())
            .position(|n| n.kind == NodeKind::Route && n.id == route.name() && n.file == f.shown);
        let Some(mode) = route.mode else {
            continue;
        };
        let span = f
            .text
            .find(&format!("mode={mode}"))
            .map(|at| Span::new(at, at + 5 + mode.len()));
        out.put(
            from,
            Want::One(NodeKind::Mode, mode),
            "routes",
            (&f.text, &f.shown),
            span,
        );
    }
}
