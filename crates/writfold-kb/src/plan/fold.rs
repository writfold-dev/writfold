//! The fold: a run's plan events into one ordered list of steps. The
//! result is a function of the set of event files alone, never of the
//! order a directory lists them in, nor of any clock:
//!
//! 1. every event is parsed and checked; an invalid one is listed, never
//!    used;
//! 2. splices are sorted by a total key (parent, ordinal, template name,
//!    digest) and each is expanded from its template snapshots (the
//!    template's, and those of the templates it includes);
//! 3. the tree is flattened post-order: a splice's steps go immediately
//!    before the step they were spliced under (the root's go in order), so
//!    a step's children come before it. A step that includes a template
//!    (`use=`) has that template's steps first, as `<step>/<name>#1/…`,
//!    then the splices made under it, in key order;
//! 4. `done-` and `skip-` events close the steps they name.
//!
//! A step's identity is its path, `<template>#<n>/<step>` under the root
//! (`change#1/implement`), longer under a spliced step
//! (`change#1/review/review#1/read-diff`). Each step's
//! window for run-record checks begins at the event that began it: its
//! splice for the first step of a splice, else the event that closed the
//! step before it.
use super::event::{self, Baseline, Done, Event, Skip, Splice};
use super::template::Template;
mod snapshots;
mod tree;
mod windows;
use tree::{Tree, expand};
use windows::windows;

/// A splice nested deeper than this is not expanded.
pub const MAX_DEPTH: usize = writfold_core::plan::MAX_DEPTH;

/// One use of a template under a parent: a splice or a static include.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Use {
    pub parent: String,
    pub template: String,
    pub digest: String,
    pub ordinal: u64,
}

/// How many splices deep a node path is: one per `#`.
pub fn depth(path: &str) -> usize {
    path.matches('#').count()
}

/// One step of the folded list.
#[derive(Clone, Debug)]
pub struct Step {
    pub path: String,
    pub id: String,
    pub gates: Vec<String>,
    /// The template it came from (name, digest and where it was read
    /// from) and the splice file that added it.
    pub template: String,
    pub digest: String,
    pub source: String,
    pub splice: String,
    /// The expanded template use, including static includes.
    pub usage: usize,
    /// Whether that splice is at the root (rather than under a step).
    pub root: bool,
    /// Whether the run's pin locks it (`unskippable`): a step a locked
    /// required template brings at the root, never one spliced later.
    pub locked: bool,
    pub done: Option<(String, Done)>,
    pub skipped: Option<(String, Skip)>,
    /// Where its window begins.
    pub begin: Baseline,
    /// A loop step's body and bounds (#76).
    pub repeat: Option<(String, super::template::Repeat)>,
    /// The records its template says it relies on (`premise=`, #257).
    pub premises: Vec<String>,
    /// Each premise its done event recorded, judged against the present;
    /// filled by [`super::Loaded::open`], empty elsewhere.
    pub premised: Vec<super::premise::Judged>,
}

impl Step {
    pub fn closed(&self) -> bool {
        self.done.is_some() || self.skipped.is_some()
    }

    /// Where its window ends: the event that closed it, if any.
    pub fn end(&self) -> Option<&Baseline> {
        match (&self.done, &self.skipped) {
            (Some((_, d)), _) => Some(&d.records),
            (None, Some((_, s))) => Some(&s.records),
            (None, None) => None,
        }
    }
}

/// A run's plan, folded.
#[derive(Clone, Debug, Default)]
pub struct Graph {
    /// Valid splices in key order, with their templates.
    pub splices: Vec<(String, Splice, Template)>,
    pub steps: Vec<Step>,
    /// Every template use that was expanded, splices and includes.
    pub uses: Vec<Use>,
    /// Event files that are unreadable, invalid or name no step: (path, why).
    pub invalid: Vec<(String, String)>,
    /// Exact current cut (not the digest of the latest revision).
    pub parent: Option<String>,
    pub tip: Option<String>,
    pub pinned: bool,
    pub policy_cut: usize,
    /// KB path, decision and open paths before it, in chain order.
    pub revisions: Vec<(String, super::revision::Revision, Vec<String>)>,
    /// No route can be derived. This is not an unplanned run.
    pub obstruction: Option<String>,
}

impl Graph {
    /// A broken revision chain cannot supply a decision or a next step.
    pub fn resolved(&self) -> crate::error::Result<()> {
        if let Some(why) = &self.obstruction {
            return Err(crate::error::KbError::Refused(format!(
                "plan revision unresolved: {why}; reconcile the recorded history before continuing"
            )));
        }
        Ok(())
    }

    /// Whether the run has a plan at all.
    pub fn planned(&self) -> bool {
        !self.splices.is_empty()
    }

    /// The kernel's view of the list.
    pub fn nodes(&self) -> Vec<writfold_core::plan::Node> {
        self.steps
            .iter()
            .map(|s| writfold_core::plan::Node {
                done: s.done.is_some(),
                skipped: s.skipped.is_some(),
            })
            .collect()
    }

    /// The current step's index.
    pub fn current(&self) -> Option<usize> {
        writfold_core::plan::current(&self.nodes())
    }

    /// The ordinal the next splice under `parent` takes.
    pub fn next_ordinal(&self, parent: &str) -> u64 {
        let used = self.uses.iter().filter(|u| u.parent == parent);
        let ordinals = self.splices.iter().filter(|(_, s, _)| s.parent == parent);
        used.map(|u| u.ordinal)
            .chain(ordinals.map(|(_, s, _)| s.ordinal))
            .max()
            .unwrap_or(0)
            + 1
    }

    /// Every gate any step names, in first-named order; a delivery
    /// (`deliver:<mode>`) is not a gate and is not listed.
    pub fn gates(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        // A gate named only by steps of an earlier loop round is history,
        // not owed (#78).
        let live = self.steps.iter().filter(|s| !self.superseded(&s.path));
        for gate in live.flat_map(|s| &s.gates) {
            if !out.contains(gate) && !crate::deliver::step::is_delivery_word(gate) {
                out.push(gate.clone());
            }
        }
        out
    }

    /// Every delivery a step owes, `(deliver:<mode>, step path)`, in step
    /// order.
    pub fn deliveries(&self) -> Vec<(String, String)> {
        let words = self
            .steps
            .iter()
            .flat_map(|s| s.gates.iter().map(move |g| (g, s)));
        words
            .filter(|(g, _)| crate::deliver::step::mode_of(g).is_some())
            .map(|(g, s)| (g.clone(), s.path.clone()))
            .collect()
    }
}

/// Read and fold the events of the run whose directory is `run_dir`,
/// under the lock list in force (the first pin's, or the newest repin's).
pub fn read(root: &std::path::Path, run_dir: &str, run: &str) -> Graph {
    let (pins, _) = super::pin::read(root, run_dir, run);
    let locked =
        super::pin::required_in_force(&pins).map_or_else(Vec::new, |(_, r)| r.unskippable.clone());
    read_under(root, run_dir, run, &locked)
}

/// [`read`], under this lock list instead of the pinned one (`plan repin`
/// asks what the list as it is now would lock).
pub fn read_under(root: &std::path::Path, run_dir: &str, run: &str, locked: &[String]) -> Graph {
    let dir = root.join(run_dir).join(event::DIR);
    let rel = format!("{run_dir}/{}", event::DIR);
    let mut invalid = Vec::new();
    let files = json_files(root, &rel, &mut invalid);
    let snapshot = |digest: &str| {
        let hex = digest.strip_prefix("sha256:")?;
        std::fs::read(dir.join(event::TEMPLATES).join(format!("{hex}.toml"))).ok()
    };
    let mut graph = fold_locked(run, &rel, files, &snapshot, locked);
    graph.invalid.extend(invalid);
    graph.invalid.sort();
    graph
}

/// Plan events and adoptions use the same listing convention. An absent
/// directory is empty; a broken link, failed listing or unread file is not.
pub(super) fn json_files(
    root: &std::path::Path,
    rel: &str,
    invalid: &mut Vec<(String, String)>,
) -> Vec<(String, String)> {
    use crate::gate::discover;
    let dir = root.join(rel);
    let (names, fault) = discover::evidence(&dir, discover::list);
    if let Some(why) = fault {
        invalid.push((rel.into(), discover::unlisted_evidence(&why)));
    }
    let mut files = Vec::new();
    for name in names {
        match std::fs::read_to_string(dir.join(&name)) {
            Ok(text) => files.push((name, text)),
            Err(e) => invalid.push((format!("{rel}/{name}"), format!("cannot be read ({e})"))),
        }
    }
    files
}

type Snapshot<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;

/// Fold event files `(name, text)` filed under `dir` (KB-relative).
/// `snapshot` returns a template snapshot's bytes by digest.
pub fn fold(run: &str, dir: &str, files: Vec<(String, String)>, snapshot: Snapshot<'_>) -> Graph {
    fold_locked(run, dir, files, snapshot, &[])
}

/// [`fold`], with the templates the run's pin locks (`unskippable`).
pub fn fold_locked(
    run: &str,
    dir: &str,
    files: Vec<(String, String)>,
    snapshot: Snapshot<'_>,
    locked: &[String],
) -> Graph {
    let mut graph = Graph::default();
    let mut splices = Vec::new();
    let mut closes: Vec<(String, Event)> = Vec::new();
    let mut library: Vec<Template> = Vec::new();
    for (name, text) in files {
        let path = format!("{dir}/{name}");
        match event::parse(&text, run, &name) {
            Err(why) => graph.invalid.push((path, why)),
            Ok(Event::Splice(s)) => match snapshots::load(&s, snapshot, &mut library) {
                Ok(t) => splices.push((path, s, t)),
                Err(why) => graph.invalid.push((path, why)),
            },
            Ok(other) => closes.push((path, other)),
        }
    }
    splices.sort_by(|a, b| {
        let key = |s: &Splice| {
            (
                s.parent.clone(),
                s.ordinal,
                s.template.clone(),
                s.digest.clone(),
            )
        };
        (key(&a.1), &a.0).cmp(&(key(&b.1), &b.0))
    });
    let mut tree = Tree {
        splices: &splices,
        library: &library,
        used: vec![false; splices.len()],
        steps: Vec::new(),
        uses: Vec::new(),
    };
    expand(&mut tree, "", 0);
    let (used, steps, uses) = (tree.used, tree.steps, tree.uses);
    graph.steps = steps;
    graph.uses = uses;
    for (i, (path, s, _)) in splices.iter().enumerate() {
        if !used[i] {
            let why = format!(
                "splices under {}, which is not a step of this plan",
                s.parent
            );
            graph.invalid.push((path.clone(), why));
        }
    }
    graph.splices = splices;
    lock(&mut graph, locked);
    close(&mut graph, closes);
    windows(&mut graph);
    graph.invalid.sort();
    graph
}

/// Mark the steps a locked required template brings at the root.
fn lock(graph: &mut Graph, locked: &[String]) {
    let roots: Vec<(&str, &str)> = (graph.splices.iter())
        .filter(|(_, s, _)| s.parent.is_empty())
        .map(|(path, s, _)| (path.as_str(), s.template.as_str()))
        .collect();
    for step in &mut graph.steps {
        let template = roots
            .iter()
            .find(|(p, _)| *p == step.splice)
            .map(|(_, t)| *t);
        step.locked = step.root && template.is_some_and(|t| locked.iter().any(|l| l == t));
    }
}

fn close(graph: &mut Graph, closes: Vec<(String, Event)>) {
    for (path, e) in closes {
        let node = match &e {
            Event::Done(d) => &d.node,
            Event::Skip(s) => &s.node,
            Event::Splice(_) => continue,
        };
        let Some(step) = graph.steps.iter_mut().find(|s| &s.path == node) else {
            let why = format!("names {node}, which is not a step of this plan");
            graph.invalid.push((path, why));
            continue;
        };
        match e {
            Event::Done(d) => step.done = Some((path, d)),
            // A skip of a step the run's pin locks counts for nothing.
            Event::Skip(_) if !writfold_core::plan::skipped(true, step.locked) => {
                let why = "a skip of a step this run cannot skip".to_owned();
                graph.invalid.push((path, why));
            }
            Event::Skip(s) => step.skipped = Some((path, s)),
            Event::Splice(_) => {}
        }
    }
}
