//! The edges the plan files draw in the definition graph: a template's
//! steps (gates, modes, `use`) and the required-templates list. Split from
//! [`super::graph_edges`] to keep that module within its budget.
use super::graph::{Graph, NodeKind};
use super::graph_edges::{Out, Want, at_file};
use super::lint::File;

/// The names a template's steps make.
pub(super) fn template_raws(g: &Graph, f: &File, out: &mut Out) {
    let from = at_file(g, NodeKind::Template, &f.shown);
    let Ok((_, _, steps)) = crate::plan::template::check(&f.text, Some(&f.stem), &f.shown) else {
        return;
    };
    for step in &steps {
        for word in &step.gates {
            let span = crate::plan::refs::span_of(&f.text, &step.id, word);
            let want = match crate::deliver::step::mode_of(word) {
                Some(mode) => Want::One(NodeKind::Mode, mode.to_owned()),
                None => Want::One(NodeKind::Gate, word.clone()),
            };
            out.put(from, want, "gates", (&f.text, &f.shown), span);
        }
        if let Some(name) = &step.include {
            let span = crate::plan::refs::span_of(&f.text, &step.id, &format!("use={name}"));
            let want = Want::One(NodeKind::Template, name.clone());
            out.put(from, want, "use", (&f.text, &f.shown), span);
        }
    }
}

/// The templates the required list names.
pub(super) fn required_raws(g: &Graph, f: &File, out: &mut Out) {
    let from = at_file(g, NodeKind::Required, &f.shown);
    let Ok((_, items)) = crate::plan::required::parse_shown(f.text.as_bytes(), &f.shown) else {
        return;
    };
    for item in items {
        let want = Want::One(NodeKind::Template, item.str().to_owned());
        out.put(
            from,
            want,
            "templates",
            (&f.text, &f.shown),
            Some(item.span),
        );
    }
}
