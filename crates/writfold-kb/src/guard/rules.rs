//! Guard rule files: `.writfold/guards/<id>.toml`, schema
//! `writfold-guard-rule/1`, in the gate definitions' TOML subset
//! ([`crate::defs::toml`]) with unknown keys refused. A rule in the KB
//! root applies to every project; one in a repository applies only under
//! that repository (it is found by walking up from the working directory,
//! never by spawning Git). Finding rules only reads files.
use super::event::Kind;
use crate::defs::{Problem, read_text};
use crate::shell;
use std::path::{Path, PathBuf};
use writfold_core::diag::Report;
use writfold_core::guard::{Action, Mode, Repeat};

pub const SCHEMA: &str = "writfold-guard-rule/1";
/// Where rules live, under the KB root or a repository.
pub const DIR: &str = ".writfold/guards";
/// The requirement names a rule may use; `gate:<id>` names one gate, and
/// `saw:<kind>:<pattern>` an event the harness reported this session.
pub const REQUIREMENTS: [&str; 21] = [
    "run.current",
    "invocation.prepared:<profile>",
    "never",
    "kb.published",
    "gates.met",
    "checkpoint.fresh",
    "sites.whole",
    "run.closed-when-done",
    "tasks.ended",
    "delivery.ready",
    "delivery.ready:<mode>",
    "gate:<id>",
    "step.met",
    "step.settled",
    "plan.fresh",
    "saw:file.read:<glob>",
    "saw:file.read.whole:<glob>",
    "saw:shell:<words>",
    "saw:skill:<name>",
    "saw:spawn:<type>",
    "saw:tool:<name>",
];

/// The event kinds a `saw:` requirement may name.
pub const SAW_KINDS: [Kind; 5] = [
    Kind::FileRead,
    Kind::Shell,
    Kind::Skill,
    Kind::Spawn,
    Kind::Tool,
];

/// Which part of the session's ledger a `saw:` requirement reads
/// (`saw_since`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Since {
    /// Since the context was last cut (the default).
    Cut,
    /// The whole session.
    Session,
}

/// Whose events meet a `saw:` requirement (`saw_by`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum By {
    /// The judged actor's own (the default: a worker has its own context).
    Actor,
    /// Anyone's in the session.
    Session,
}

impl Since {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "cut" => Some(Since::Cut),
            "session" => Some(Since::Session),
            _ => None,
        }
    }
}

impl By {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "actor" => Some(By::Actor),
            "session" => Some(By::Session),
            _ => None,
        }
    }
}

/// When a rule is evaluated.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    PreToolUse,
    Stop,
}

/// One requirement from the fixed vocabulary.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Require {
    /// The current-run pointer names an open run.
    RunCurrent,
    /// Every gate the run owes for this repository is met.
    GatesMet,
    /// This gate is met.
    Gate(String),
    /// A checkpoint covers every write and shell call this session
    /// recorded since the context was last cut (#474).
    CheckpointFresh,
    /// The session left its session-start mark and its census has no hole
    /// (#745): the proved `census::whole_fact`.
    SitesWhole,
    /// The session's own run finished its plan, a close would pass clean
    /// and the run is still open: unmet (#399, stop rules only).
    ClosedWhenDone,
    /// The judged actor has no background task still running (#989, stop
    /// rules only). A host that keeps none meets it.
    TasksEnded,
    /// The plan's current step owes nothing.
    StepMet,
    /// `step.met`, or the current step is a spent loop (#79).
    StepSettled,
    /// Every done step outside superseded rounds still holds (#377).
    PlanFresh,
    /// The session's ledger holds, since the last cut and by this actor,
    /// an event of this kind that the pattern names (#186); with `true`
    /// (`saw:file.read.whole:`, #371), reads of a file the pattern names
    /// that reach its last line in order.
    Saw(Kind, String, bool),
    /// Every KB record of this clone is on the upstream its branch tracks,
    /// as last fetched or pushed (#243).
    Published,
    /// Never met (#247): a matched rule always takes its action. The
    /// constant fact `Unmet` (`Calculus.no_never_passes`).
    Never,
    /// The current run holds an invocation of this agent profile with no
    /// report yet (#250).
    Prepared(String),
    /// Every live delivery candidate of the current run (of this mode,
    /// when one is named) is ready (#475): met only when the run's
    /// candidates were all read, unmet by one that is not ready.
    DeliveryReady(Option<String>),
}

impl Require {
    /// The requirement as a rule writes it.
    pub fn name(&self) -> String {
        match self {
            Require::RunCurrent => "run.current".into(),
            Require::Published => "kb.published".into(),
            Require::Never => "never".into(),
            Require::Prepared(p) => format!("invocation.prepared:{p}"),
            Require::DeliveryReady(None) => "delivery.ready".into(),
            Require::DeliveryReady(Some(m)) => format!("delivery.ready:{m}"),
            Require::GatesMet => "gates.met".into(),
            Require::CheckpointFresh => "checkpoint.fresh".into(),
            Require::SitesWhole => "sites.whole".into(),
            Require::ClosedWhenDone => "run.closed-when-done".into(),
            Require::TasksEnded => "tasks.ended".into(),
            Require::StepMet => "step.met".into(),
            Require::StepSettled => "step.settled".into(),
            Require::PlanFresh => "plan.fresh".into(),
            Require::Gate(id) => format!("gate:{id}"),
            Require::Saw(kind, pattern, true) => format!("saw:{}.whole:{pattern}", kind.name()),
            Require::Saw(kind, pattern, false) => format!("saw:{}:{pattern}", kind.name()),
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "run.current" => Some(Require::RunCurrent),
            "kb.published" => Some(Require::Published),
            "never" => Some(Require::Never),
            "gates.met" => Some(Require::GatesMet),
            "checkpoint.fresh" => Some(Require::CheckpointFresh),
            "sites.whole" => Some(Require::SitesWhole),
            "run.closed-when-done" => Some(Require::ClosedWhenDone),
            "tasks.ended" => Some(Require::TasksEnded),
            "delivery.ready" => Some(Require::DeliveryReady(None)),
            _ if text.starts_with("delivery.ready:") => text
                .strip_prefix("delivery.ready:")
                .filter(|m| crate::write::is_slug(m))
                .map(|m| Require::DeliveryReady(Some(m.to_owned()))),
            "step.met" => Some(Require::StepMet),
            "step.settled" => Some(Require::StepSettled),
            "plan.fresh" => Some(Require::PlanFresh),
            _ if text.starts_with("saw:") => saw(text),
            _ if text.starts_with("invocation.prepared:") => text
                .strip_prefix("invocation.prepared:")
                .filter(|p| crate::write::is_slug(p))
                .map(|p| Require::Prepared(p.to_owned())),
            _ => text
                .strip_prefix("gate:")
                .filter(|id| crate::write::is_slug(id))
                .map(|id| Require::Gate(id.to_owned())),
        }
    }
}

/// `saw:<kind>:<pattern>`, with a kind of [`SAW_KINDS`] and a pattern
/// that names something; `saw:file.read.whole:<glob>` asks for the whole.
fn saw(text: &str) -> Option<Require> {
    let (kind, pattern) = text.strip_prefix("saw:")?.split_once(':')?;
    let (kind, whole) = match kind {
        "file.read.whole" => ("file.read", true),
        other => (other, false),
    };
    let kind = Kind::parse(kind).filter(|k| SAW_KINDS.contains(k))?;
    let pattern = pattern.trim();
    (!pattern.is_empty()).then(|| Require::Saw(kind, pattern.to_owned(), whole))
}

/// One parsed rule.
#[derive(Clone, Debug)]
pub struct Rule {
    pub id: String,
    /// Shown path: `.writfold/guards/<id>.toml`, or `<dir>/.writfold/…`
    /// for a repository rule.
    pub path: String,
    pub event: Event,
    /// Commands as words (`git commit`), matched as a prefix of a simple
    /// command.
    pub commands: Vec<Vec<String>>,
    /// `command_has` and `command_lacks` (#397): words the matched
    /// command must hold, or must not hold, for the rule to judge it.
    pub words: super::rule_words::Words,
    /// Tool names; one ending in `*` takes every name that begins with the
    /// rest ([`writfold_core::rulescope::pattern_takes`], #397).
    pub tools: Vec<String>,
    /// Kinds of effect (`read`, `write`, `shell`, `skill`, `spawn`,
    /// `tool`) the rule judges under any host (#476,
    /// [`super::rule_kinds`]); empty: not scoped by kind.
    pub kinds: Vec<writfold_core::rulescope::kind::Kind>,
    /// File-path globs with `!` exclusions ([`writfold_core::scope`]),
    /// relative to the file's repository; empty: any call of `tools`.
    pub paths: Vec<String>,
    /// Repository-name patterns with `!` exclusions; empty: every one.
    pub repos: Vec<String>,
    /// Actor-type patterns with `!` exclusions (`main` for the main
    /// conversation); empty: every actor.
    pub agents: Vec<String>,
    /// `spawns` (#250): the agent types a spawn starts that this rule
    /// judges; `*` and `!` as in `repos`; empty: every call it matches.
    pub spawns: Vec<String>,
    /// What a `saw:` requirement reads, and whose events meet it.
    pub saw_since: Since,
    pub saw_by: By,
    pub require: Vec<Require>,
    pub action: Action,
    /// How often a stop rule nudges; `Session` for a pre-tool-use rule.
    pub repeat: Repeat,
    /// A blocking stop rule's limit per turn (`action = "block"`, #184);
    /// `None` for a stop rule that nudges and for a pre-tool-use rule.
    pub block: Option<usize>,
    /// `audit`: judged and logged, never decides the call.
    pub mode: Mode,
    /// The last day an audit rule audits (`audit_until`).
    pub audit_until: Option<super::audit_end::End>,
    /// Set by [`Rule::at`] when an audit rule's end has passed: the day it
    /// ended. The rule then enforces.
    pub lapsed: Option<String>,
    pub description: String,
}

impl Rule {
    /// Whether one invocation's words are a command this rule names
    /// ([`shell::matches`]: a whole-word prefix, not before a lone
    /// `--help`).
    pub fn names(&self, words: &[String]) -> bool {
        self.commands.iter().any(|c| shell::matches(c, words))
    }
}

/// Parse and check one rule file whose name is `<stem>.toml`; every
/// fault is in the report ([`super::rule_check`]).
pub fn parse(text_in: &str, stem: &str, path: &str) -> Result<Rule, Report> {
    super::rule_check::check(text_in, stem, path)
}

/// Whether anything is at `path`: a directory, or something that should
/// have been one and is then reported unreadable, never skipped (#63).
fn present(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// Whether rules are written under `guards`: its directory or the flows
/// directory beside it (#721).
fn written(guards: &Path) -> bool {
    present(guards) || present(&super::flow::beside(guards, "").0)
}

/// The KB root's rule directory, when anything is there.
pub fn root_dir(kb: &Path) -> Option<(PathBuf, String)> {
    let root = kb.join(DIR);
    written(&root).then(|| (root, DIR.to_owned()))
}

/// The nearest `.writfold/guards/` at or above `dir` when it is not the
/// KB root's (found by `stat`, never by Git), with its shown path.
pub fn near_dir(kb: &Path, dir: &Path) -> Option<(PathBuf, String)> {
    let (top, found) = dir
        .ancestors()
        .map(|d| (d, d.join(DIR)))
        .find(|(_, d)| written(d))?;
    // Compare the directories that hold both (`.writfold/`): the guards
    // directory itself may not exist when the rules are flow files only.
    let canon = |d: &Path| d.parent().and_then(|p| std::fs::canonicalize(p).ok());
    let same = match (canon(&kb.join(DIR)), canon(&found)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    };
    (!same).then(|| (found, format!("{}/{DIR}", top.display())))
}

/// The rule directories that apply at `cwd`: the KB root's, then the
/// nearest `.writfold/guards/` at or above `cwd` when it is another one.
/// Only paths where something exists are returned, so no rule means no
/// work; one that is not a listable directory is reported by [`read`].
pub fn dirs(kb: &Path, cwd: &Path) -> Vec<(PathBuf, String)> {
    root_dir(kb).into_iter().chain(near_dir(kb, cwd)).collect()
}

/// Every rule of `dirs`, and every file that does not parse, with all its
/// faults. An ID defined twice keeps the first (the KB root's) and
/// reports the second.
pub fn read(dirs: &[(PathBuf, String)]) -> (Vec<Rule>, Vec<Problem>) {
    let mut found: Vec<Rule> = Vec::new();
    let mut problems = Vec::new();
    for (dir, shown) in dirs {
        // A rule directory that cannot be listed in full is a fault, never
        // "no rules" (#63).
        let (mut names, why) = match present(dir) {
            true => {
                let (_, names, why) =
                    crate::gate::discover::classify(dir, crate::gate::discover::list);
                (names, why)
            }
            false => (Vec::new(), None),
        };
        if let Some(why) = why {
            problems.push(crate::gate::discover::unlisted(DIR, shown, &why));
        }
        names.retain(|n| n.ends_with(".toml") && !n.starts_with('.'));
        names.sort();
        for name in names {
            let stem = name.trim_end_matches(".toml");
            let path = format!("{shown}/{name}");
            let parsed = read_text(&dir.join(&name), &path).and_then(|text| {
                parse(&text, stem, &path).map_err(|report| Problem {
                    path: path.clone(),
                    report,
                })
            });
            match parsed {
                Ok(r) if found.iter().any(|f| f.id == r.id) => {
                    problems.push(twice(&r));
                }
                Ok(r) => found.push(r),
                Err(problem) => problems.push(problem),
            }
        }
        // The flows beside the directory compile to rules (#721).
        let (flows, dir) = super::flow::beside(dir, shown);
        let (read, bad) = super::flow::load(&flows, &dir);
        problems.extend(bad);
        for rule in read.into_iter().flat_map(|f| f.rows).map(|r| r.rule) {
            match found.iter().any(|f| f.id == rule.id) {
                true => problems.push(twice(&rule)),
                false => found.push(rule),
            }
        }
    }
    (found, problems)
}

/// Whether a rule of this ID meets a `required` entry: the rule itself, or
/// for `flow:<id>` any row of that flow (#721).
pub fn provides(rule: &str, required: &str) -> bool {
    match required.strip_prefix("flow:") {
        Some(flow) => rule
            .strip_prefix(flow)
            .is_some_and(|rest| rest.starts_with('.')),
        None => rule == required,
    }
}

/// A rule whose ID another rule file already defines.
pub fn twice(rule: &Rule) -> Problem {
    let why = format!("rule {} is defined twice", rule.id);
    Problem::whole(&rule.path, &rule.path, "file.twice", why)
}

/// Every rule that applies at `cwd`, and the files that do not parse.
pub fn all(kb: &Path, cwd: &Path) -> (Vec<Rule>, Vec<Problem>) {
    read(&dirs(kb, cwd))
}
