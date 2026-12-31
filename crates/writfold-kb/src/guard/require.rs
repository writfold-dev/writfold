//! Gathering the facts a matched guard rule requires: the current run,
//! the gates it owes (judged as `gate status` judges them) and the plan's
//! current and done steps. Only this part opens the index or spawns Git,
//! and it runs only after a rule matched. When the KB
//! cannot be read, every requirement is [`Fact::Unknown`], which takes the
//! rule's action ([`writfold_core::guard::decide`]).
use super::rules::{By, Require, Rule, Since};
use super::waived::Waived;
use crate::index::query::{self, Rec};
use crate::runs::facts::{self, DeliveryFound, FactKind, GateLine, JudgedGates, PreparedFound};
use crate::session::Session;
use crate::subject::Subject;
use crate::workspace::{GitTool, Workspace, seat};
use std::path::{Path, PathBuf};
use writfold_core::guard::Fact;

pub(crate) mod close;
mod fact;
use fact::fact;
mod checkpoint;
mod closed;
mod delivery;
mod fresh;
mod gates;
mod load;
mod prepared;
mod published;
mod records;
mod saw;
mod scope;
mod settled;
mod step;
mod viewed;
mod whole;
pub use saw::{REPORTS, Who};
use step::step;

/// One requirement's fact, and (when it is not met) what is owed and the
/// command that would meet it.
#[derive(Clone, Debug)]
pub struct Owed {
    pub fact: Fact,
    pub text: String,
    /// The waived gates this requirement was met by.
    pub waived: Vec<Waived>,
}

impl Owed {
    fn met() -> Self {
        Self {
            fact: Fact::Met,
            text: String::new(),
            waived: Vec::new(),
        }
    }

    /// The kernel's fact, with what is owed when it is not met.
    fn of(fact: Fact, text: String) -> Self {
        match fact {
            Fact::Met => Self::met(),
            _ => Self {
                fact,
                text,
                waived: Vec::new(),
            },
        }
    }
}

/// For each rule: `None` when its `repos` leave this repository out,
/// else one [`Owed`] per requirement, in order.
pub type Evaluated = Vec<Option<Vec<Owed>>>;

const START: &str = "start one: writfold kb checkpoint --new-run --project P --task T --note TEXT";

/// The KB path families a requirement is derived from (#1394).
pub fn derived_paths(require: &Require) -> &'static [&'static str] {
    facts::derived_paths(fact_kind(require))
}

/// Whether KB-relative `path` can affect `require` (#1394).
pub fn path_affects(require: &Require, path: &str) -> bool {
    facts::path_affects(fact_kind(require), path)
}

fn fact_kind(require: &Require) -> FactKind {
    match require {
        Require::RunCurrent => FactKind::RunCurrent,
        Require::GatesMet => FactKind::GatesMet,
        Require::Gate(_) => FactKind::Gate,
        Require::CheckpointFresh => FactKind::CheckpointFresh,
        Require::SitesWhole => FactKind::SitesWhole,
        Require::ClosedWhenDone => FactKind::ClosedWhenDone,
        Require::StepMet => FactKind::StepMet,
        Require::StepSettled => FactKind::StepSettled,
        Require::PlanFresh => FactKind::PlanFresh,
        Require::Saw(..) => FactKind::Saw,
        Require::Published => FactKind::Published,
        Require::Never => FactKind::Never,
        Require::Prepared(_) => FactKind::Prepared,
        Require::DeliveryReady(_) => FactKind::DeliveryReady,
        Require::RecordSettled(_) => FactKind::RecordSettled,
    }
}

/// What every requirement is looked up in, gathered once.
struct Facts {
    run: Result<Rec, String>,
    /// The run the pointers name and the pointer that chose it.
    found: Option<seat::Found>,
    /// The run's effective state (`open`, `closed`, …).
    state: String,
    subject: Result<Option<Subject>, String>,
    /// The judged gates; `None` until a rule asks.
    gates: Option<Result<JudgedGates, String>>,
    /// `step.met` and `step.settled` (#79), judged together.
    step: Option<(Owed, Owed)>,
    /// `plan.fresh` (#377); `None` until a rule asks.
    fresh: Option<Owed>,
    /// `sites.whole` (#745); `None` until a rule asks.
    whole: Option<Owed>,
    /// `run.closed-when-done` (#399); `None` until a rule asks.
    closed: Option<Owed>,
    /// The session's ledger (#186); `None` until a rule asks.
    saw: Option<saw::Seen>,
    /// The judged actor's type, for `agents`.
    actor_type: Option<String>,
    /// What the clone holds on no other machine (#243); `None` until asked.
    published: Option<crate::published::Publication>,
    prepared: Option<PreparedFound>,
    /// The run's delivery candidates and which are ready (#475).
    delivery: Option<DeliveryFound>,
    /// Whether the subject is a declared repository (#248); `None` until a
    /// rule's `repos` asks.
    declared: Option<Fact>,
    /// `record.settled:<id>` verdicts keyed by record ID (#1888).
    settled_records: std::collections::BTreeMap<String, Owed>,
}

/// Where a group of matched rules is judged: a directory, or a command
/// whose directory cannot be told (the text says why and what to do).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Place {
    At(PathBuf),
    Unknown(String),
}

/// Where a group was judged, for the guard log: the current run and the
/// subject repository's name, when known.
#[derive(Clone, Debug, Default)]
pub struct Context {
    pub run: Option<String>,
    pub repo: Option<String>,
    /// The run the pointers name, with the pointer that chose it, and
    /// whether another run is open (asked only when a rule owes something).
    pub read: super::refusal::Read,
    /// Nothing was read, because the KB has no index yet, one is being
    /// built, or it is too far behind for a hook ([`super::unbuilt`]).
    pub unbuilt: bool,
}

/// Evaluate every rule's requirements at `cwd`.
pub fn evaluate(ws: &Workspace, cwd: &Path, now: i64, rules: &[&Rule]) -> Evaluated {
    evaluate_read(ws, cwd, now, rules).0
}

/// [`evaluate`], with the run that was read and the pointer that chose it.
pub fn evaluate_read(
    ws: &Workspace,
    cwd: &Path,
    now: i64,
    rules: &[&Rule],
) -> (Evaluated, super::refusal::Read) {
    let groups = [(Place::At(cwd.to_path_buf()), rules.to_vec())];
    evaluate_at(ws, now, &groups, &Who::seat(ws))
        .into_iter()
        .next()
        .map(|(evaluated, context)| (evaluated, context.read))
        .unwrap_or_default()
}

/// [`scope::takes_actor`] for a start's text.
pub fn takes_actor(agents: &[String], actor_type: Option<&str>) -> bool {
    scope::takes_actor(agents, actor_type)
}

/// [`scope::takes_stop`] for the stop rules.
pub(super) fn scope_takes_stop(agents: &[String], actor_type: Option<&str>, main: bool) -> bool {
    scope::takes_stop(agents, actor_type, main)
}

/// [`scope::repos_fact`]: what a rule's `repos` say of the repository at
/// `dir`.
pub(super) fn repos_fact(ws: &Workspace, repos: &[String], dir: &Path) -> Fact {
    scope::repos_fact(ws, repos, dir)
}

/// [`evaluate_read`] for the stop of a named actor (#720).
pub fn evaluate_read_for(
    ws: &Workspace,
    cwd: &Path,
    now: i64,
    rules: &[&Rule],
    who: &Who,
) -> (Evaluated, super::refusal::Read) {
    let groups = [(Place::At(cwd.to_path_buf()), rules.to_vec())];
    evaluate_at(ws, now, &groups, who)
        .into_iter()
        .next()
        .map(|(evaluated, context)| (evaluated, context.read))
        .unwrap_or_default()
}

/// Every requirement of every group unknown, for `why`: nothing was read.
/// `unbuilt` when the way out is the command that builds the index or
/// brings it up to date ([`super::unbuilt`]).
pub fn unknown(
    groups: &[(Place, Vec<&Rule>)],
    why: &str,
    unbuilt: bool,
) -> Vec<(Evaluated, Context)> {
    let all = |rules: &[&Rule]| -> Evaluated {
        rules
            .iter()
            .map(|r| {
                Some(
                    r.require
                        .iter()
                        .map(|_| Owed::of(Fact::Unknown, why.to_owned()))
                        .collect(),
                )
            })
            .collect()
    };
    groups
        .iter()
        .map(|(_, rules)| {
            let context = Context {
                unbuilt,
                ..Context::default()
            };
            (all(rules), context)
        })
        .collect()
}

/// Evaluate each group of rules at its place, opening the KB once.
pub fn evaluate_at(
    ws: &Workspace,
    now: i64,
    groups: &[(Place, Vec<&Rule>)],
    who: &Who,
) -> Vec<(Evaluated, Context)> {
    let unknown = |why: String, unbuilt: bool| unknown(groups, &why, unbuilt);
    let tool = match GitTool::locate() {
        Ok(tool) => tool,
        Err(e) => return unknown(format!("cannot read the KB ({e})"), false),
    };
    // A hook whose rules read only what its view of the index covers
    // decides through that view (#1285). When there is none, the index
    // is opened as before, which says why it cannot be read; why there
    // was no view is said beside that (#1441).
    let viewed = Session::through_view(ws, &tool, now, viewed::listed(groups));
    let session = match viewed::session(viewed, || Session::for_decision(ws, &tool, now)) {
        Ok(session) => session,
        Err((why, unbuilt)) => return unknown(why, unbuilt),
    };
    groups
        .iter()
        .map(|(place, rules)| {
            let facts = gather(&session, place, rules, who);
            let evaluated = judged(&facts, rules);
            let owes = (evaluated.iter().flatten().flatten()).any(|o| o.fact != Fact::Met);
            let others_open = match &facts.found {
                Some(f) if owes && f.level != "session" => facts::others_open(&session, &f.id),
                _ => false,
            };
            let context = Context {
                run: facts.run.as_ref().ok().map(|rec| rec.id.clone()),
                repo: facts
                    .subject
                    .as_ref()
                    .ok()
                    .and_then(Option::as_ref)
                    .map(|s| s.name.clone()),
                read: super::refusal::Read {
                    found: facts.found.clone(),
                    others_open,
                },
                unbuilt: false,
            };
            (evaluated, context)
        })
        .collect()
}

/// Each rule's facts, or `None` when its `repos` leave the subject out.
fn judged(facts: &Facts, rules: &[&Rule]) -> Evaluated {
    rules
        .iter()
        .map(|rule| {
            if !scope::takes(&rule.repos, &facts.subject, facts.declared)
                || !scope::takes_actor(&rule.agents, facts.actor_type.as_deref())
            {
                return None;
            }
            Some(
                rule.require
                    .iter()
                    .map(|q| fact(facts, (rule.saw_since, rule.saw_by), q))
                    .collect(),
            )
        })
        .collect()
}

fn current_run_record(
    session: &Session<'_>,
    place: &Place,
    id: Option<&str>,
) -> std::result::Result<query::Rec, String> {
    match id {
        None => {
            let seat = match place {
                Place::At(cwd) => session.ws.seat.moved_to(session.ws, cwd),
                Place::Unknown(_) => session.ws.seat.clone(),
            };
            Err(
                crate::declared::applies::another_project_at(session.ws, &seat)
                    .unwrap_or_else(|| format!("no current KB run; {START}")),
            )
        }
        Some(id) => match query::record(&session.conn, id) {
            Ok(Some(rec)) if rec.kind == "run" => Ok(rec),
            Ok(_) => Err(format!(
                "the current-run pointer names {id}, which is not a run in the KB; {START}"
            )),
            Err(e) => Err(super::unbuilt::unread(&e)),
        },
    }
}

fn gather(session: &Session<'_>, place: &Place, rules: &[&Rule], who: &Who) -> Facts {
    let found = match place {
        Place::At(cwd) => facts::current_run(session, Some(cwd)),
        Place::Unknown(_) => facts::current_run(session, None),
    };
    let run = current_run_record(session, place, found.as_ref().map(|f| f.id.as_str()));
    let subject = records::subject_of(session, place, &run);
    let wants = |f: fn(&Require) -> bool| rules.iter().any(|r| r.require.iter().any(f));
    let state = run
        .as_ref()
        .map(|rec| facts::run_state(session, rec))
        .unwrap_or_default();
    let mut facts = Facts {
        run,
        found,
        state,
        subject,
        gates: None,
        step: None,
        fresh: None,
        whole: None,
        closed: None,
        saw: None,
        actor_type: who.actor_type.clone(),
        published: None,
        declared: None,
        prepared: None,
        delivery: None,
        settled_records: std::collections::BTreeMap::new(),
    };
    records::read(session, &mut facts, wants);
    if rules.iter().any(|r| scope::asks_declared(&r.repos))
        && let Ok(Some(s)) = &facts.subject
    {
        facts.declared = Some(scope::declared_fact(&session.ws.root, s));
    }
    if wants(|q| matches!(q, Require::Published)) {
        facts.published =
            (session.ws.repo.as_ref()).map(|repo| crate::published::read(repo, &session.ws.look));
    }
    if wants(|q| matches!(q, Require::Saw(..) | Require::CheckpointFresh)) {
        let at = match place {
            Place::At(cwd) => cwd.clone(),
            Place::Unknown(_) => session.ws.root.clone(),
        };
        facts.saw = Some(saw::Seen::read(session.ws, who, at));
    }
    if wants(|q| matches!(q, Require::GatesMet | Require::Gate(_))) {
        facts.gates = Some(match place {
            Place::At(_) => judge(session, &facts),
            Place::Unknown(why) => Err(why.clone()),
        });
    }
    if wants(|q| matches!(q, Require::ClosedWhenDone)) {
        let at = match place {
            Place::At(cwd) => cwd.clone(),
            Place::Unknown(_) => session.ws.root.clone(),
        };
        facts.closed = Some(closed::owed(session, &facts, &at));
    }
    if wants(|q| matches!(q, Require::SitesWhole)) {
        facts.whole = Some(whole::owed(session.ws, who));
    }
    if wants(|q| matches!(q, Require::PlanFresh)) {
        facts.fresh = Some(fresh::at(session, &facts, place));
    }
    if wants(|q| matches!(q, Require::StepMet | Require::StepSettled)) {
        facts.step = Some(step_at(session, &facts, place));
    }
    gather_settled(session, place, rules, &mut facts);
    facts
}

fn gather_settled(session: &Session<'_>, place: &Place, rules: &[&Rule], facts: &mut Facts) {
    let at = match place {
        Place::At(cwd) => cwd.as_path(),
        Place::Unknown(_) => session.ws.root.as_path(),
    };
    for rule in rules {
        for req in &rule.require {
            if let Require::RecordSettled(id) = req
                && !facts.settled_records.contains_key(id)
            {
                facts
                    .settled_records
                    .insert(id.clone(), settled::judge(session, at, id));
            }
        }
    }
}

/// `step.met` and `step.settled` where a group is judged: unknown at a
/// place that cannot be told.
fn step_at(session: &Session<'_>, facts: &Facts, place: &Place) -> (Owed, Owed) {
    match place {
        Place::At(cwd) => step(session, facts, cwd),
        Place::Unknown(why) => {
            let unknown = Owed::of(Fact::Unknown, why.clone());
            (unknown.clone(), unknown)
        }
    }
}

/// Judge every defined gate of the run on the subject through the typed
/// `run` facts provider (#1394).
fn judge(session: &Session<'_>, facts: &Facts) -> Result<JudgedGates, String> {
    let rec = facts.run.as_ref().map_err(String::clone)?;
    let subject = match &facts.subject {
        Ok(Some(subject)) => subject,
        Ok(None) => return Err("no subject repository here".into()),
        Err(why) => return Err(why.clone()),
    };
    facts::judge_gates(session, rec, subject)
}

/// `saw_since` and `saw_by` when a rule does not set them.
const DEFAULT_SAW: (Since, By) = (Since::Cut, By::Actor);
