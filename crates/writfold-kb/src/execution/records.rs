//! A run's invocations and candidates in the view, read by their own
//! readers ([`crate::agents::invocation::list`],
//! [`crate::deliver::candidate::list`]). An invocation (`agent prepare`'s
//! record) is an observation: prepared for a profile, at a step, under the
//! definitions it lists with the digests it recorded. A candidate names
//! the invocation it reports and the mode it is of; one that names an
//! invocation this run does not hold is unresolved. A check receipt in a
//! candidate's directory is checked evidence about it and a statement is
//! attested or waived, by its own `kind`; neither carries a standing here,
//! which is the delivery's judgment, shown on the step. A record that does
//! not read is left over. Tested.
use super::defs::{Defs, revision};
use super::template::edge;
use super::{Class, Edge, Left, Node, Target, View};
use crate::agents::DefKind;
use crate::agents::invocation::{self, Record};
use crate::defs::lint::Kind;
use crate::plan::Loaded;
use std::path::Path;

/// Every invocation and candidate of the run.
pub fn read(root: &Path, loaded: &Loaded, d: &Defs, view: &mut View) {
    let (run, run_dir) = (&loaded.rec.id, crate::runs::dir(&loaded.rec));
    for found in invocation::list(root, &run_dir, run) {
        match &found.record {
            Ok(r) => invoked(root, d, view, (&found.path, r)),
            Err(why) => left(view, &found.path, why),
        }
    }
    for c in crate::deliver::candidate::list(root, &run_dir, run) {
        let m = match &c.manifest {
            Ok(m) => m,
            Err(why) => {
                left(view, &c.dir, why);
                continue;
            }
        };
        let id = format!("candidate:{}", c.dir);
        view.nodes
            .push(node(&id, "candidate", &c.dir, Some(c.digest())));
        let manifest = format!("{}/delivery.json", c.dir);
        let mode = d.file_target(Kind::Mode, &m.mode);
        view.edges
            .push(observed(&id, "of-mode", mode, &format!("{manifest}#mode")));
        if let Some(inv) = &m.invocation {
            let to = format!("invocation:{}", invocation::path(&run_dir, inv));
            let target = exists(view, &to);
            view.edges.push(observed(
                &id,
                "reports",
                (target, to),
                &format!("{manifest}#invocation"),
            ));
        }
        if let Some(step) = &m.step {
            let to = format!("step:{run}:{step}");
            let target = exists(view, &to);
            view.edges.push(observed(
                &id,
                "at-step",
                (target, to),
                &format!("{manifest}#step"),
            ));
        }
        evidence(root, view, &id, &c.dir);
    }
}

fn left(view: &mut View, what: &str, why: &str) {
    view.left.push(Left {
        scope: "run",
        what: what.to_owned(),
        why: why.to_owned(),
    });
}

fn node(id: &str, kind: &'static str, path: &str, revision: Option<String>) -> Node {
    Node {
        id: id.to_owned(),
        kind,
        root: "kb".into(),
        path: path.to_owned(),
        revision,
        ..Node::default()
    }
}

fn observed(from: &str, rel: &'static str, to: (Target, String), source: &str) -> Edge {
    edge(from, rel, to, source, Class::Observation)
}

fn exists(view: &View, id: &str) -> Target {
    match view.node(id) {
        Some(_) => Target::Resolved,
        None => Target::Unresolved,
    }
}

/// One invocation: prepared for its profile, at its step, under the
/// definitions it recorded.
fn invoked(root: &Path, d: &Defs, view: &mut View, (path, r): (&str, &Record)) {
    let id = format!("invocation:{path}");
    let bytes = std::fs::read(root.join(path)).ok();
    view.nodes.push(node(
        &id,
        "invocation",
        path,
        bytes.as_deref().map(revision),
    ));
    let fact = d.table.fact(DefKind::Agent, &r.agent);
    let to = match (Target::of(fact), d.table.find(DefKind::Agent, &r.agent)) {
        (Target::Resolved, Some(p)) => d.roots.id("agent", &p.shown, &p.id),
        _ => format!("agent:*:{}", r.agent),
    };
    let mut e = observed(
        &id,
        "prepared-for",
        (Target::of(fact), to),
        &format!("{path}#agent"),
    );
    e.revision = Some(r.closure.clone());
    view.edges.push(e);
    let step = format!("step:{}:{}", r.run, r.step);
    let target = exists(view, &step);
    view.edges.push(observed(
        &id,
        "at-step",
        (target, step),
        &format!("{path}#step"),
    ));
    for used in r.definitions.iter().filter(|u| u.kind != "instructions") {
        let to = d.roots.id(&used.kind, &used.path, &used.id);
        let target = exists(view, &to);
        let mut e = observed(&id, "used", (target, to), &format!("{path}#definitions"));
        e.revision = Some(used.digest.clone());
        view.edges.push(e);
    }
}

/// The check receipts and statements in a candidate's directory.
fn evidence(root: &Path, view: &mut View, candidate: &str, dir: &str) {
    for (sub, kind, rel) in [
        ("checks", "receipt", "checks"),
        ("statements", "statement", "states"),
    ] {
        for (path, bytes) in files(root, &format!("{dir}/{sub}")) {
            let Some(bytes) = bytes else {
                left(view, &path, "cannot be read");
                continue;
            };
            let class = match kind {
                "receipt" => Some(Class::Checked),
                _ => said(&bytes),
            };
            let Some(class) = class else {
                left(view, &path, "not a statement this view can read");
                continue;
            };
            let id = format!("{kind}:{path}");
            view.nodes
                .push(node(&id, kind, &path, Some(revision(&bytes))));
            view.edges.push(edge(
                &id,
                rel,
                (Target::Resolved, candidate.to_owned()),
                &path,
                class,
            ));
        }
    }
}

/// A statement's class, by the `kind` it records.
fn said(bytes: &[u8]) -> Option<Class> {
    let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    match v.get("kind").and_then(serde_json::Value::as_str)? {
        "attested" => Some(Class::Attested),
        "waived" => Some(Class::Waived),
        _ => None,
    }
}

/// The `.json` files of a KB directory, by name, with their bytes when
/// they read.
fn files(root: &Path, dir: &str) -> Vec<(String, Option<Vec<u8>>)> {
    let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = (entries.flatten())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".json") && !n.starts_with('.'))
        .collect();
    names.sort();
    (names.into_iter())
        .map(|n| {
            let path = format!("{dir}/{n}");
            let bytes = std::fs::read(root.join(&path)).ok();
            (path, bytes)
        })
        .collect()
}
