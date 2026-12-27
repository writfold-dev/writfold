//! How the checkers of one run start (#1280): with no sandbox, as for a
//! person at a terminal and for an agent in open; or, for any other call of
//! an agent, in the sandbox a command gets, with the network only for a
//! checker whose kind declares it and whose call holds it. One that may not
//! start that way is not started: its tokens keep the stored verdict, and
//! the answer says why. Nothing a checker says in the sandbox is stored: it
//! sees less than the operator's own run does, without the network or the
//! home folder, and may take that for a verdict.
use super::super::kinds::{self, Freshness, Kinds};
use super::spawn;
use std::cell::LazyCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use writfold_runtime::contain::{self, Tools};

/// What the caller's call holds for its checkers.
#[derive(Clone, Debug)]
pub enum Checkers {
    /// No sandbox.
    Free,
    /// The sandbox with the session's tool roots, and the network for those
    /// of `network` that declare it.
    Sandboxed { network: Vec<String>, tools: Tools },
}

/// The sandbox one checker starts in.
#[derive(Clone, Debug)]
pub(super) struct Boxed {
    pub kb: PathBuf,
    pub tools: Tools,
    pub network: bool,
}

/// What becomes of one kind's checker.
pub(super) enum Start {
    Free,
    Sandbox(Boxed),
    /// Not started, and why.
    Stored(&'static str),
}

/// The one step that asks a checker that was not heard here.
pub(super) const OWN_RUN: &str = "`writfold kb stale` in your own terminal";

pub(super) const NEEDS_NETWORK: &str = "it needs the network and nothing holds it";
pub(super) const UNCONTAINED: &str = "containment is not available here";

/// Whether the sandbox can be had, asked once a run and only where needed.
pub(super) type Available = LazyCell<bool, fn() -> bool>;

pub(super) fn probe() -> Available {
    LazyCell::new(contain::available)
}

pub(super) fn start(
    how: &Checkers,
    (root, available): (&Path, &Available),
    kinds: &Kinds,
    kind: &str,
) -> Start {
    let Checkers::Sandboxed { network, tools } = how else {
        return Start::Free;
    };
    let declared = kinds.get(kind).is_some_and(|kind| kind.network);
    let name = kinds.checker(kind).unwrap_or_default();
    if declared && !network.iter().any(|one| one == name) {
        return Start::Stored(NEEDS_NETWORK);
    }
    if !**available {
        return Start::Stored(UNCONTAINED);
    }
    Start::Sandbox(Boxed {
        kb: root.to_owned(),
        tools: tools.clone(),
        network: declared,
    })
}

/// A kind of this run whose verdicts are not stored: its checker was not
/// started, or ran in the sandbox.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Stored {
    pub kind: String,
    pub checker: String,
    pub why: Unkept,
}

/// Why a kind's verdicts of a run are not stored.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unkept {
    /// Its checker was not started.
    Held(&'static str),
    /// It ran in the sandbox and answered.
    Shown,
    /// It ran in the sandbox and did not answer.
    Failed,
    /// It was not found.
    Absent,
}

impl Stored {
    /// The line of an answer; `differ` counts the verdicts it shows that are
    /// not the stored ones.
    pub fn line(&self, differ: usize) -> String {
        let program = spawn::program(&self.checker);
        match self.why {
            Unkept::Held(why) => {
                format!("{program}: from the stored verdicts, {why}; {OWN_RUN} asks it")
            }
            Unkept::Shown => format!(
                "{program}: it ran in the sandbox, so its verdicts are shown and not stored ({differ} of them not what is stored); {OWN_RUN} stores them"
            ),
            Unkept::Failed => format!(
                "{program}: it failed in the sandbox, so the verdicts stored earlier are kept; {OWN_RUN} asks it with no sandbox, and a checker that needs the network declares `network = \"allowed\"` in its kind"
            ),
            Unkept::Absent => {
                let why = spawn::missing(&self.checker);
                let step = spawn::left_out(&self.checker).map(|_| format!("; {OWN_RUN} asks it"));
                format!(
                    "{why}, so the verdicts stored earlier are kept{}",
                    step.unwrap_or_default()
                )
            }
        }
    }
}

/// The checkers that a run over the KB at `root` would start: each one's
/// name, and whether a kind of it declares the network. None where the
/// declarations cannot be read: the verb says why.
pub fn installed(root: &Path) -> Vec<(String, bool)> {
    let Ok(kinds) = kinds::read(root) else {
        return Vec::new();
    };
    let checked = kinds
        .iter()
        .filter(|kind| kind.freshness == Freshness::Checked);
    let declared: BTreeSet<(&str, bool)> = checked
        .filter_map(|kind| Some((kind.checker.as_deref()?, kind.network)))
        .collect();
    let mut all: Vec<(String, bool)> = Vec::new();
    for (name, network) in declared {
        if spawn::find(name).is_none() {
            continue;
        }
        // Sorted, so the one that declares it comes after.
        match all.last_mut().filter(|(last, _)| last == name) {
            Some(last) => last.1 |= network,
            None => all.push((name.to_owned(), network)),
        }
    }
    all
}
