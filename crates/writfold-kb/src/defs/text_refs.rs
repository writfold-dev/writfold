//! The instruction text a skill, an agent profile and a gate hand to an
//! agent, with the references [`super::md_refs`] read in it. One reading
//! shared by the definition graph (edges of kind `text`) and `kb lint`'s
//! `text.ref-undefined` and `text.path-missing`.
use super::graph::NodeKind;
use super::graph_edges::words;
use super::lint::{File, Kind};
use super::md_refs::{self, Found};
use crate::agents::{DefKind, Instructions};
use crate::gate::def::Origin;
use std::path::PathBuf;
use writfold_core::diag::Span;

/// One text a definition hands to an agent.
pub struct Source {
    pub kind: NodeKind,
    pub id: String,
    pub origin: Origin,
    /// The definition's file.
    pub owner: String,
    /// Where the text is written: the instruction file, or the definition
    /// file for an inline string.
    pub shown: String,
    pub text: String,
    /// For an inline string: the key that holds it (positions in the text
    /// are then not positions in the file).
    pub inline: Option<Span>,
    /// The root holding the definition.
    pub root: PathBuf,
    /// The directory links are relative to, relative to `root`.
    pub dir: PathBuf,
    pub refs: Vec<Found>,
}

/// The text of every skill, profile and gate among `all` that has one and
/// can be read (an unreadable one is the definition's own error).
pub fn sources(all: &[File]) -> Vec<Source> {
    let mut out = Vec::new();
    for d in &crate::agents::refs::read(all) {
        let Some(f) = all.iter().find(|f| f.shown == d.shown) else {
            continue;
        };
        let kind = match d.kind {
            DefKind::Skill => NodeKind::Skill,
            DefKind::Agent => NodeKind::Agent,
            DefKind::Tool => continue,
        };
        let made = match &d.instructions {
            Instructions::None => None,
            Instructions::Inline(text) => {
                let key = words(&f.text, "instructions").first().map(|(_, s)| *s);
                Some((text.clone(), f.shown.clone(), key, PathBuf::new()))
            }
            Instructions::File(rel) => {
                let real = crate::gate::places::resolve(&d.top, rel).ok();
                let text = real.and_then(|p| std::fs::read_to_string(p).ok());
                text.map(|t| (t, shown_of(f, rel), None, parent_of(rel)))
            }
        };
        if let Some((text, shown, inline, dir)) = made {
            out.push(source(
                (kind, &d.id),
                f,
                (text, shown, inline),
                (d.top.clone(), dir),
            ));
        }
    }
    for f in all.iter().filter(|f| f.kind == Kind::Gate) {
        let Some(i) = gate_instructions(f) else {
            continue;
        };
        out.push(i);
    }
    out
}

/// What an id form names; the path and flow forms name no definition.
pub fn node_kind(form: md_refs::Form) -> Option<NodeKind> {
    use md_refs::Form;
    match form {
        Form::Skill => Some(NodeKind::Skill),
        Form::Agent => Some(NodeKind::Agent),
        Form::Gate => Some(NodeKind::Gate),
        Form::Deliver => Some(NodeKind::Mode),
        Form::Flow | Form::Path | Form::Link => None,
    }
}

fn gate_instructions(f: &File) -> Option<Source> {
    let d = crate::gate::def_check::check(&f.text, &f.stem, f.origin, &f.dir, &f.shown).ok()?;
    let rel = d.instructions_path()?;
    let text = std::fs::read_to_string(f.dir.join(&d.instructions.as_ref()?.path)).ok()?;
    let root = crate::agents::inspect::top_of(&f.dir);
    let shown = shown_of(f, &rel);
    Some(source(
        (NodeKind::Gate, &f.stem),
        f,
        (text, shown, None),
        (root, parent_of(&rel)),
    ))
}

fn source(
    (kind, id): (NodeKind, &str),
    f: &File,
    (text, shown, inline): (String, String, Option<Span>),
    (root, dir): (PathBuf, PathBuf),
) -> Source {
    let refs = md_refs::read(&text);
    Source {
        kind,
        id: id.to_owned(),
        origin: f.origin,
        owner: f.shown.clone(),
        shown,
        text,
        inline,
        root,
        dir,
        refs,
    }
}

/// An instruction file as rows show it: the definition's prefix and `rel`.
fn shown_of(f: &File, rel: &str) -> String {
    let prefix = f.shown.find(".writfold/").map_or("", |at| &f.shown[..at]);
    format!("{prefix}{rel}")
}

fn parent_of(rel: &str) -> PathBuf {
    std::path::Path::new(rel)
        .parent()
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// `target` from `dir`, both relative to the root, with `.` and `..`
/// folded: `None` when it leaves the root.
pub fn within(dir: &std::path::Path, target: &str) -> Option<PathBuf> {
    use std::path::Component;
    let mut parts: Vec<std::ffi::OsString> = Vec::new();
    let joined = dir.join(target);
    for c in joined.components() {
        match c {
            Component::Normal(n) => parts.push(n.to_owned()),
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(parts.iter().collect())
}
