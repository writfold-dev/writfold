//! The edges a flow's rows draw in the definition graph, split from
//! [`super::graph_edges`] to keep that module within its budget.
use super::graph::{Graph, NodeKind};
use super::graph_edges::{Out, Want, require_want, span_of, words};
use super::lint::File;

/// The names a flow's rows make: each row's requirements and spawns, from
/// the row's own node.
pub(super) fn raws(g: &Graph, f: &File, out: &mut Out) {
    let Ok(flow) = crate::guard::flow::read(&f.text, &f.stem, &f.shown) else {
        return;
    };
    let found = words(&f.text, "require");
    let spawned = words(&f.text, "spawns");
    for row in &flow.rows {
        let from = g
            .nodes
            .iter()
            .position(|n| n.kind == NodeKind::Rule && n.file == f.shown && n.id == row.rule.id);
        for req in &row.rule.require {
            if let Some(want) = require_want(req) {
                let span = span_of(&found, &req.name());
                out.put(from, want, "require", (&f.text, &f.shown), span);
            }
        }
        for pattern in row.rule.spawns.iter().filter(|p| !p.starts_with('!')) {
            let span = span_of(&spawned, pattern);
            let want = Want::Glob(NodeKind::Agent, pattern.clone());
            out.put(from, want, "spawns", (&f.text, &f.shown), span);
        }
    }
}
