//! Templates in the view: a template's steps are nodes
//! `template-step:<root>:<template>/<step>`, each owing the gates and
//! deliveries its step string names, as declarations of the template file.
//! Parsing is [`crate::plan::template`]'s. Tested.
use super::defs::Defs;
use super::{Class, Edge, Node, Target, View};
use crate::defs::lint::Kind;

/// Each readable template's steps and what each owes.
pub fn templates(d: &Defs, view: &mut View) {
    for f in (d.files.iter()).filter(|f| f.kind == Kind::Template && f.report.errors() == 0) {
        let Ok(t) = crate::plan::template::parse_shown(f.text.as_bytes(), Some(&f.stem), &f.shown)
        else {
            continue;
        };
        let (root, path) = d.roots.split(&f.shown);
        let from = format!("template:{root}:{}", f.stem);
        for step in &t.steps {
            let id = format!("template-step:{root}:{}/{}", t.name, step.id);
            view.nodes.push(Node {
                id: id.clone(),
                kind: "template-step",
                root: root.clone(),
                path: path.to_owned(),
                revision: Some(t.digest.clone()),
                ..Node::default()
            });
            let source = format!("{}#steps", f.shown);
            view.edges.push(declared(
                &from,
                "has-step",
                (Target::Resolved, id.clone()),
                &source,
            ));
            for gate in &step.gates {
                view.edges
                    .push(declared(&id, "owes", owed(d, gate), &source));
            }
            if let Some(include) = &step.include {
                let to = d.file_target(Kind::Template, include);
                view.edges.push(declared(&id, "uses", to, &source));
            }
        }
    }
}

/// The definition a step word names: a delivery mode, else a gate.
pub(super) fn owed(d: &Defs, word: &str) -> (Target, String) {
    let mode =
        crate::deliver::step::mode_of(word).or_else(|| crate::deliver::step::posted_of(word));
    match mode {
        Some(mode) => d.file_target(Kind::Mode, mode),
        None => d.file_target(Kind::Gate, word),
    }
}

pub(super) fn declared(
    from: &str,
    rel: &'static str,
    (target, to): (Target, String),
    source: &str,
) -> Edge {
    edge(from, rel, (target, to), source, Class::Declaration)
}

pub(super) fn edge(
    from: &str,
    rel: &'static str,
    (target, to): (Target, String),
    source: &str,
    class: Class,
) -> Edge {
    Edge {
        from: from.to_owned(),
        rel,
        to,
        target,
        source: source.to_owned(),
        class,
        standing: None,
        revision: None,
    }
}
