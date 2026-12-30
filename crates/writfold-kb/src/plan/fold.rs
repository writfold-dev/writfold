//! The fold: a run's plan events into one ordered list of steps. The
//! result is a function of the set of event files alone, never of the
//! order a directory lists them in, nor of any clock:
//!
//! 1. every event is parsed and checked; an invalid one is listed, never
//!    used;
//! 2. splices are sorted by a total key (parent, ordinal, template name,
//!    digest) and each is expanded from its template snapshots (the
//!    template's, and those of the templates it includes);
//! 3. the recorded route orders whole root steps before their children
//!    are expanded; the tree is flattened post-order: a splice's steps go immediately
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
use super::event::{Baseline, Done, Skip, Splice};
use super::template::Template;
pub(super) mod evidence;
mod files;
mod replay;
mod snapshots;
#[cfg(test)]
mod tests;
mod tree;
mod windows;
pub(super) use files::{Read, recorded};
pub use files::{fold, fold_locked, read, read_under};
pub(super) use snapshots::Snapshots;

type Snapshot<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;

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

/// `saw`-based step window edges carried on a folded [`Step`] (#1775).
#[derive(Clone, Debug, Default)]
pub struct StepSaw {
    pub splice_saw: Vec<String>,
    pub prev_saw: Option<Vec<String>>,
    pub prev_kb: Vec<String>,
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
    /// Every valid `done` record naming this step (sorted by path, #1775).
    pub dones: Vec<(String, Done)>,
    pub skipped: Option<(String, Skip)>,
    /// Every valid taken `skip` record naming this step (sorted by path, #1775).
    pub skips: Vec<(String, Skip)>,
    /// A skip recorded on disk that did not count under Law W (`skipped_from`, #1847).
    pub untaken_skip: Option<(String, Skip)>,
    /// Where its window begins (legacy count baseline).
    pub begin: Baseline,
    /// `saw`-based window edges (#1775).
    pub saw: StepSaw,
    /// A loop step's body and bounds (#76).
    pub repeat: Option<(String, super::template::Repeat)>,
    /// The records its template says it relies on (`premise=`, #257).
    pub premises: Vec<String>,
    /// Each premise its done event recorded, judged against the present;
    /// filled by [`super::Loaded::open`], empty elsewhere.
    pub premised: Vec<super::premise::JudgedPremise>,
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

    /// Whether this step is done and also carries a skip that no `done` saw (#1775).
    pub fn has_unseen_skip(&self) -> bool {
        if self.dones.is_empty() || self.skips.is_empty() {
            return false;
        }
        self.skips.iter().any(|(skip_path, _)| {
            let rel = skip_path
                .split_once("/plan/")
                .map_or(skip_path.as_str(), |(_, tail)| tail);
            let rel_with_dir = format!("plan/{rel}");
            !self.dones.iter().any(|(_, d)| {
                d.saw
                    .iter()
                    .any(|s| s == &rel_with_dir || s == skip_path || s == rel)
            })
        })
    }

    /// The `saw`-based window for this step (when `saw` metadata is present, #1775).
    pub fn saw_window(&self, done: Option<&Done>) -> Option<super::records::SawWindow> {
        let step_saw = match done {
            Some(d) => d.saw.clone(),
            None => self
                .done
                .as_ref()
                .map(|(_, d)| d.saw.clone())
                .or_else(|| self.skipped.as_ref().map(|(_, s)| s.saw.clone()))
                .unwrap_or_default(),
        };
        let closed = done.is_some() || self.closed();
        if self.saw.prev_saw.is_none() && step_saw.is_empty() {
            return None;
        }
        Some(super::records::SawWindow {
            prev_saw: self.saw.prev_saw.clone().unwrap_or_default(),
            step_saw,
            closed,
            prev_kb: self.saw.prev_kb.clone(),
        })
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
    /// Completeness across every pin's covered splices (#1812).
    pub part: super::pin::Part,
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

    /// Whether every splice covered by the run's pins is present (#1812).
    pub fn whole(&self) -> writfold_core::plan::part::Whole {
        self.part.whole()
    }

    /// The kernel's view of the list.
    pub fn nodes(&self) -> Vec<writfold_core::plan::Node> {
        let done_ids = self.done_step_ids();
        self.steps
            .iter()
            .enumerate()
            .map(|(i, s)| writfold_core::plan::Node {
                done: writfold_core::plan::step_done(
                    u32::try_from(i + 1).unwrap_or(u32::MAX),
                    &done_ids,
                ),
                skipped: s.skipped.is_some(),
            })
            .collect()
    }

    /// One-based step IDs repeated once per `done` record on that step.
    fn done_step_ids(&self) -> Vec<u32> {
        self.steps
            .iter()
            .enumerate()
            .flat_map(|(i, s)| {
                let id = u32::try_from(i + 1).unwrap_or(u32::MAX);
                std::iter::repeat_n(id, s.dones.len())
            })
            .collect()
    }

    /// Number of done steps (each step counts once regardless of how many
    /// `done` files name it, #1775).
    pub fn done_count(&self) -> usize {
        let step_ids: Vec<u32> = (1..=self.steps.len())
            .map(|i| u32::try_from(i).unwrap_or(u32::MAX))
            .collect();
        let done_ids = self.done_step_ids();
        writfold_core::plan::done_count(&step_ids, &done_ids)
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

/// Check every sibling list in expansion order, not just body splices.
pub(super) fn bad_slots(graph: &Graph) -> usize {
    let mut positions = std::collections::BTreeMap::new();
    graph
        .uses
        .iter()
        .filter(|u| {
            let position = positions.entry(&u.parent).or_insert(0_u64);
            *position = position.saturating_add(1);
            writfold_core::exit_history::slot(u.ordinal, *position, false, 0, 0).is_none()
        })
        .count()
}

/// Each splice had to be reached at its start. The first open step of
/// the proved fold may itself be deep inside several of those subtrees.
pub(super) fn unreached(graph: &Graph, mut starts: std::collections::BTreeSet<String>) -> usize {
    let Some(open) = graph.current() else {
        return 0;
    };
    for step in graph.steps.iter().take(open.saturating_add(1)) {
        if starts.is_empty() {
            break;
        }
        for path in super::ancestors(&step.path) {
            starts.remove(path);
        }
    }
    starts.len()
}

/// Read the separate adoption log; it is not part of a plan revision. An absent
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
        match crate::files::text(dir.join(&name)) {
            Ok(text) => files.push((name, text)),
            Err(e) => invalid.push((format!("{rel}/{name}"), format!("cannot be read ({e})"))),
        }
    }
    files
}
