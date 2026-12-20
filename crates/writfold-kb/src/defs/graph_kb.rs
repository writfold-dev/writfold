//! The definition graph of a KB as `kb lint` reads it: the KB root's
//! definition files and those of the repository holding the working
//! directory. One place gathers them for the verbs that read the graph
//! outside the lint (`kb policy --use`), so they agree with `kb lint`.
use super::graph::{Graph, Handoff};
use super::lint::{File, enclosing, files, queries};
use crate::agents::Def;
use crate::gate::def::Origin;
use std::path::Path;

/// What was read.
pub struct Read {
    pub graph: Graph,
    pub defs: Vec<Def>,
}

/// The graph of the KB at `kb` and the repository enclosing `cwd`.
pub fn read(kb: &Path, cwd: &Path) -> Read {
    let mut all: Vec<File> = files(kb, Origin::Kb, "");
    all.extend(queries(kb));
    all.extend(super::lint_site::file(kb));
    all.extend(super::lint_runs::file(kb));
    all.extend(super::lint_links::file(kb));
    if let Some(top) = enclosing(kb, cwd) {
        let name = top
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        all.extend(files(&top, Origin::Repo, &format!("{name}:")));
    }
    let defs = crate::agents::refs::read(&all);
    let graph = Graph::build_from(&all, &Handoff::Absent, &defs);
    Read { graph, defs }
}
