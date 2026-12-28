//! Building the full project-wide definition graph (`kb lint`, `kb policy
//! --use`) from all read definition files, `handoff.toml`, and instruction
//! text. Pure graph types live in [`crate::defs::graph`].
use super::graph_edges;
pub use crate::defs::files::File;
pub use crate::defs::graph::{Edge, Graph, HANDOFF, Handoff, Node, NodeKind, Place, Via};
pub(crate) use crate::defs::graph::{Raw, Want, place};

/// The graph of the files `kb lint` read and the KB root's `handoff.toml`.
pub fn build(all: &[File], handoff: &Handoff) -> Graph {
    let defs = crate::agents::refs::read(all);
    build_from(all, handoff, &defs)
}

/// [`build`] over definitions already read.
pub fn build_from(all: &[File], handoff: &Handoff, defs: &[crate::agents::Def]) -> Graph {
    let mut graph = Graph::default();
    graph_edges::nodes(&mut graph, all, handoff, defs);
    let raws = graph_edges::raws(&graph, all, handoff, defs);
    for raw in raws {
        graph.resolve(raw);
    }
    graph
}
