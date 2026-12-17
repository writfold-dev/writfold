//! The definitions of the view: every tool, skill, agent profile, plan
//! template, gate and delivery mode file in the KB root and the repository
//! in view, read by `kb lint`'s reader ([`crate::defs::lint::files`]).
//!
//! A node's identity is `<kind>:<root>:<id>`, the root `kb` or the
//! repository's name, never a machine-local path; its revision is the
//! digest of the file's bytes. A file with errors is no node: it is left
//! over. The closure references of a profile and a skill resolve through
//! the facts `agent inspect` reads ([`crate::agents::refs::Table::fact`]);
//! a template, gate or mode reference resolves when exactly one readable
//! file of that kind has that name (none: unresolved, two: ambiguous). A
//! profile's closure judgment is `agent inspect`'s, copied. Tested.
use super::{Class, Edge, Left, Node, Read, Root, Target, View};
use crate::agents::refs::Table;
use crate::agents::{Def, DefKind};
use crate::defs::lint::{File, Kind};
use crate::gate::def::Origin;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// The repository holding the second definition root, with its name.
pub type Top = (PathBuf, String);

/// `sha256:<hex>` of some bytes: a node's revision.
pub fn revision(bytes: &[u8]) -> String {
    format!("sha256:{}", crate::index::hex(&Sha256::digest(bytes)))
}

/// The node kind of a definition file, when the view reads that kind.
pub fn kind_word(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::Tool => Some("tool"),
        Kind::Skill => Some("skill"),
        Kind::Agent => Some("agent"),
        Kind::Template => Some("template"),
        Kind::Gate => Some("gate"),
        Kind::Mode => Some("delivery-mode"),
        _ => None,
    }
}

fn dir_name(top: &Path) -> String {
    (top.file_name()).map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// The repository named by `--repo`, else the one enclosing the working
/// directory; one named that is not a directory is a missing root.
pub fn repository(kb: &Path, cwd: &Path, repo: Option<&Path>, view: &mut View) -> Option<Top> {
    let top = match repo {
        Some(r) if cwd.join(r).is_dir() => cwd.join(r),
        Some(r) => {
            view.roots.push(Root {
                scope: "definitions",
                root: dir_name(r),
                read: Read::Missing,
            });
            return None;
        }
        None => crate::defs::lint::enclosing(kb, cwd)?,
    };
    let name = dir_name(&top);
    Some((top, name))
}

/// Which root a row's path belongs to, and the path within it.
pub struct Roots {
    /// The repository's row prefix (`<dir>:`) and its root name.
    repo: Option<(String, String)>,
}

impl Roots {
    pub fn split<'a>(&self, shown: &'a str) -> (String, &'a str) {
        match &self.repo {
            Some((prefix, name)) if shown.starts_with(prefix.as_str()) => {
                (name.clone(), shown.get(prefix.len()..).unwrap_or(shown))
            }
            _ => ("kb".to_owned(), shown),
        }
    }

    /// The node identity of a definition shown at `shown`.
    pub fn id(&self, kind: &str, shown: &str, name: &str) -> String {
        format!("{kind}:{}:{name}", self.split(shown).0)
    }
}

/// What the definitions read: the files, the closure table and the roots.
pub struct Defs {
    pub files: Vec<File>,
    pub table: Table,
    pub roots: Roots,
}

/// Read both definition roots into `view`.
pub fn read(kb: &Path, top: Option<&Top>, view: &mut View) -> Defs {
    let mut files = crate::defs::lint::files(kb, Origin::Kb, "");
    view.roots.push(root("kb", Read::Read));
    let same = |t: &Path| std::fs::canonicalize(t).ok() == std::fs::canonicalize(kb).ok();
    let mut roots = Roots { repo: None };
    if let Some((top, name)) = top.filter(|(t, _)| !same(t)) {
        let prefix = format!("{}:", dir_name(top));
        files.extend(crate::defs::lint::files(top, Origin::Repo, &prefix));
        view.roots.push(root(name, Read::Read));
        roots.repo = Some((prefix, name.clone()));
    }
    let table = crate::agents::refs::table(&files);
    let read = Defs {
        files,
        table,
        roots,
    };
    for f in &read.files {
        node(&read, f, view);
    }
    for d in &read.table.defs {
        closure(&read, d, view);
    }
    super::template::templates(&read, view);
    read
}

fn root(name: &str, read: Read) -> Root {
    Root {
        scope: "definitions",
        root: name.to_owned(),
        read,
    }
}

fn node(r: &Defs, f: &File, view: &mut View) {
    let Some(kind) = kind_word(f.kind) else {
        return;
    };
    if f.stem.is_empty() || f.report.errors() > 0 {
        let why = match f.stem.is_empty() {
            true => "the directory cannot be listed",
            false => "the file has errors: writfold kb lint",
        };
        view.left.push(Left {
            scope: "definitions",
            what: f.shown.clone(),
            why: why.into(),
        });
        return;
    }
    let (root, path) = r.roots.split(&f.shown);
    let mut n = Node {
        id: format!("{kind}:{root}:{}", f.stem),
        kind,
        root,
        path: path.to_owned(),
        revision: Some(revision(f.text.as_bytes())),
        ..Node::default()
    };
    if f.kind == Kind::Tool {
        n.contract = r
            .table
            .defs
            .iter()
            .find(|d| d.shown == f.shown)
            .and_then(|d| d.contract);
    }
    if f.kind == Kind::Agent {
        n.judgment = judgment(&r.table, &f.stem);
    }
    view.nodes.push(n);
}

/// `agent inspect`'s answer for a profile: its closure digest, or why not.
fn judgment(t: &Table, id: &str) -> Vec<(String, String)> {
    match crate::agents::inspect::decide(t, id).1 {
        Ok(digest) => vec![
            ("answer".into(), "admitted".into()),
            ("digest".into(), digest),
        ],
        Err(why) => vec![("answer".into(), "refused".into()), ("refused".into(), why)],
    }
}

impl Defs {
    /// A closure reference to `id` as a `kind`, from `from` under `key`.
    fn closure_edge(
        &self,
        from: &Def,
        (rel, key): (&'static str, &str),
        kind: DefKind,
        id: &str,
    ) -> Edge {
        let target = Target::of(self.table.fact(kind, id));
        let to = match (target, self.table.find(kind, id)) {
            (Target::Resolved, Some(d)) => self.roots.id(kind.word(), &d.shown, &d.id),
            _ => format!("{}:*:{id}", kind.word()),
        };
        Edge {
            from: self.roots.id(from.kind.word(), &from.shown, &from.id),
            rel,
            to,
            target,
            source: format!("{}#{key}", from.shown),
            class: Class::Declaration,
            standing: None,
            revision: None,
        }
    }

    /// The node a reference to file `name` of `kind` resolves to: exactly
    /// one readable file of that kind and name.
    pub fn file_target(&self, kind: Kind, name: &str) -> (Target, String) {
        let word = kind_word(kind).unwrap_or("definition");
        let named = (self.files.iter()).filter(|f| f.kind == kind && f.stem == name);
        let readable: Vec<&File> = named.clone().filter(|f| f.report.errors() == 0).collect();
        let target = match (readable.len(), named.count()) {
            (1, 1) => Target::Resolved,
            (0, _) => Target::Unresolved,
            _ => Target::Ambiguous,
        };
        let to = match (target, readable.first()) {
            (Target::Resolved, Some(f)) => self.roots.id(word, &f.shown, name),
            _ => format!("{word}:*:{name}"),
        };
        (target, to)
    }
}

/// A profile's and a skill's references, each an authored declaration.
fn closure(r: &Defs, d: &Def, view: &mut View) {
    let mut push = |e: Edge| view.edges.push(e);
    match d.kind {
        DefKind::Agent => {
            for s in &d.skills {
                push(r.closure_edge(d, ("includes", "skills"), DefKind::Skill, s));
            }
            for t in &d.tools {
                push(r.closure_edge(d, ("grants", "tools"), DefKind::Tool, t));
            }
        }
        DefKind::Skill => {
            for t in &d.tools {
                push(r.closure_edge(d, ("requires", "tools"), DefKind::Tool, t));
            }
            if let Some(plan) = &d.plan {
                let (target, to) = r.file_target(Kind::Template, plan);
                let mut e = r.closure_edge(d, ("names-plan", "plan"), DefKind::Skill, plan);
                (e.target, e.to) = (target, to);
                push(e);
            }
        }
        DefKind::Tool => {}
    }
    for gate in &d.needs {
        let (target, to) = r.file_target(Kind::Gate, gate);
        let mut e = r.closure_edge(d, ("needs", "needs"), DefKind::Tool, gate);
        (e.target, e.to) = (target, to);
        push(e);
    }
}
