//! A run's plan in the view. Its steps are nodes `step:<run>:<path>`,
//! folded from its events by [`crate::plan`]: each is an instance of a
//! template step (an observation, pinning the snapshot it was spliced
//! from) and owes what that snapshot names (declarations); once judged,
//! what it stands on is [`super::standing`]'s. A done step's recorded
//! premises point at the KB records they name, with the revision recorded
//! (observations). A run that cannot be found or read, its subject
//! repository when none is found, and each invalid event are left over.
//! Tested.
use super::defs::Defs;
use super::template::{declared, edge, owed};
use super::{Class, Left, Node, Read, Root, Target, View};
use crate::error::Result;
use crate::plan::Loaded;
use crate::plan::fold::Step;
use crate::plan::premise::Now;
use crate::session::Session;
use std::path::Path;

/// The run named, else the current one, with its plan; a run that cannot
/// be found or read is a root of the run scope not read.
pub fn open(
    session: &Session<'_>,
    run: Option<&str>,
    repo: Option<&Path>,
    cwd: &Path,
    view: &mut View,
) -> Option<Loaded> {
    let named = run.unwrap_or("current").to_owned();
    let rec = match crate::gate::target(session, run) {
        Ok(rec) => rec,
        Err(e) => {
            miss(view, &named, Read::Missing, e.to_string());
            return None;
        }
    };
    match Loaded::open(session, Some(&rec.id), repo, cwd) {
        Ok(loaded) => {
            view.roots.push(run_root(&rec.id, Read::Read));
            view.run = Some(rec.id);
            Some(loaded)
        }
        Err(e) => {
            miss(view, &rec.id, Read::Unread, e.to_string());
            None
        }
    }
}

/// A run that could not be read: a root of the run scope, and why.
fn miss(view: &mut View, named: &str, read: Read, why: String) {
    view.roots.push(run_root(named, read));
    view.left.push(Left {
        scope: "run",
        what: format!("run {named}"),
        why,
    });
}

fn run_root(name: &str, read: Read) -> Root {
    Root {
        scope: "run",
        root: format!("run:{name}"),
        read,
    }
}

/// The template step nodes named `<template>/<step>` in any root.
fn template_step(view: &View, template: &str, step: &str) -> (Target, String) {
    let suffix = format!(":{template}/{step}");
    let found: Vec<&Node> = (view.nodes.iter())
        .filter(|n| n.kind == "template-step" && n.id.ends_with(&suffix))
        .collect();
    match (found.len(), found.first()) {
        (1, Some(n)) => (Target::Resolved, n.id.clone()),
        (n, _) => (Target::count(n), format!("template-step:*{suffix}")),
    }
}

/// The run's steps, what each owes and stands on, its premises, its
/// invalid events and its reflection.
pub fn read(session: &Session<'_>, loaded: &Loaded, d: &Defs, view: &mut View) -> Result<()> {
    let run = loaded.rec.id.clone();
    let run_id = format!("run:{run}");
    let run_dir = crate::runs::dir(&loaded.rec);
    view.nodes.push(Node {
        id: run_id.clone(),
        kind: "run",
        root: "kb".into(),
        path: run_dir.clone(),
        ..Node::default()
    });
    let subject = loaded.subject.as_ref().map(|s| s.name.clone());
    let read = if subject.is_some() {
        Read::Read
    } else {
        Read::Unread
    };
    let root = subject.unwrap_or_else(|| "subject".into());
    view.roots.push(Root {
        scope: "run",
        root,
        read,
    });
    let judged = loaded.judged(session)?;
    let current = loaded.graph.current();
    for (i, step) in loaded.graph.steps.iter().enumerate() {
        let gates = judged.as_ref().and_then(|j| j.get(i));
        instance(d, view, (&run, &run_dir), step, current == Some(i));
        if let Some(gates) = gates {
            super::standing::stands(
                session.ws.root.as_path(),
                view,
                &format!("step:{run}:{}", step.path),
                gates,
            );
        }
    }
    for (path, why) in &loaded.graph.invalid {
        view.left.push(Left {
            scope: "run",
            what: path.clone(),
            why: why.clone(),
        });
    }
    super::standing::reflection(session.ws.root.as_path(), &run_id, &run_dir, view);
    Ok(())
}

fn state(step: &Step, current: bool) -> &'static str {
    match (&step.done, &step.skipped, current) {
        (Some(_), _, _) => "done",
        (None, Some(_), _) => "skipped",
        (None, None, true) => "current",
        (None, None, false) => "later",
    }
}

/// One instantiated step: its node, the template step it instantiates,
/// what its snapshot owes, and its recorded premises.
fn instance(d: &Defs, view: &mut View, (run, run_dir): (&str, &str), step: &Step, current: bool) {
    let id = format!("step:{run}:{}", step.path);
    let closed = step
        .done
        .as_ref()
        .map(|(p, _)| p)
        .or(step.skipped.as_ref().map(|(p, _)| p));
    view.nodes.push(Node {
        id: id.clone(),
        kind: "step",
        root: "kb".into(),
        path: closed.unwrap_or(&step.splice).clone(),
        state: Some(state(step, current).into()),
        ..Node::default()
    });
    let to = template_step(view, &step.template, &step.id);
    let mut of = edge(&id, "instance-of", to, &step.splice, Class::Observation);
    of.revision = Some(step.digest.clone());
    view.edges.push(of);
    let hex = step.digest.strip_prefix("sha256:").unwrap_or(&step.digest);
    let snapshot = format!("{run_dir}/plan/templates/{hex}.toml#steps");
    for gate in &step.gates {
        view.edges
            .push(declared(&id, "owes", owed(d, gate), &snapshot));
    }
    let Some((done, _)) = &step.done else {
        return;
    };
    for p in &step.premised {
        let target = match &p.now {
            Now::At { .. } => Target::Resolved,
            Now::Ambiguous(_) => Target::Ambiguous,
            Now::Missing | Now::Unreadable => Target::Unresolved,
        };
        let to = format!("record:{}", p.recorded.record);
        if let Now::At { path, blob } = &p.now {
            view.nodes.push(Node {
                id: to.clone(),
                kind: "record",
                root: "kb".into(),
                path: path.clone(),
                revision: Some(blob.clone()),
                ..Node::default()
            });
        }
        let mut e = edge(&id, "premise", (target, to), done, Class::Observation);
        e.revision = Some(p.recorded.blob.clone());
        view.edges.push(e);
    }
}
