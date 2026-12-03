//! What a judged step stands on, and a run's reflection. Each gate's
//! standing is copied from [`crate::plan::judge`], the judgment `plan
//! status` shows; a gate whose standing rests on a receipt, statement or
//! candidate gets an edge to it of the class that standing stands on
//! ([`super::Class::of`], law P). A reflection is recorded and nothing
//! about its quality or use is judged. Tested.
use super::defs::revision;
use super::template::edge;
use super::{Class, Node, Target, View};
use std::path::Path;

/// The node a gate's evidence path names: a candidate (its directory), a
/// statement, or a receipt.
pub fn evidence_id(path: &str) -> (&'static str, String) {
    match path.strip_suffix("/candidate.md") {
        Some(dir) => ("candidate", format!("candidate:{dir}")),
        None if path.contains("/statements/") => ("statement", format!("statement:{path}")),
        None => ("receipt", format!("receipt:{path}")),
    }
}

/// A judged step's gates: each standing copied, and an edge to the record
/// it stands on, of that standing's class.
pub(super) fn stands(root: &Path, view: &mut View, step: &str, gates: &[crate::plan::judge::Gate]) {
    let judgment = gates.iter().map(|g| (g.id.clone(), g.shown().to_owned()));
    let judgment: Vec<(String, String)> = judgment.collect();
    if let Some(n) = view.nodes.iter_mut().find(|n| n.id == step) {
        n.judgment = judgment;
    }
    for g in gates {
        let (Some(standing), Some(path)) = (g.standing, &g.evidence) else {
            continue;
        };
        let (kind, id) = evidence_id(path);
        let bytes = std::fs::read(root.join(path)).ok();
        let target = if bytes.is_some() {
            Target::Resolved
        } else {
            Target::Unresolved
        };
        if kind != "candidate"
            && let Some(bytes) = &bytes
        {
            view.nodes.push(Node {
                id: id.clone(),
                kind,
                root: "kb".into(),
                path: path.clone(),
                revision: Some(revision(bytes)),
                ..Node::default()
            });
        }
        let mut e = edge(step, "stands-on", (target, id), path, Class::of(standing));
        e.standing = Some(standing.name().to_owned());
        e.revision = Some(g.content.clone()).filter(|c| !c.is_empty());
        view.edges.push(e);
    }
}

/// The run's checkpoint, when it has one: a reflection is recorded, and
/// nothing about its quality or use is judged.
pub(super) fn reflection(root: &Path, run_id: &str, run_dir: &str, view: &mut View) {
    let path = format!("{run_dir}/checkpoint.md");
    let Ok(bytes) = std::fs::read(root.join(&path)) else {
        return;
    };
    let id = format!("reflection:{path}");
    view.nodes.push(Node {
        id: id.clone(),
        kind: "reflection",
        root: "kb".into(),
        path: path.clone(),
        revision: Some(revision(&bytes)),
        ..Node::default()
    });
    view.edges.push(edge(
        run_id,
        "reflection",
        (Target::Resolved, id),
        &path,
        Class::Observation,
    ));
}
