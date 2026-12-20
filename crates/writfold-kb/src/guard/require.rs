//! Gathering the facts a matched guard rule requires: the current run,
//! the gates it owes (judged as `gate status` judges them) and the plan's
//! current and done steps. Only this part opens the index or spawns Git,
//! and it runs only after a rule matched. When the KB
//! cannot be read, every requirement is [`Fact::Unknown`], which takes the
//! rule's action ([`writfold_core::guard::decide`]).
use super::rules::{By, Require, Rule, Since};
use super::waived::Waived;
use crate::gate::status::{self, Filings};
use crate::gate::subject::Subject;
use crate::index::query::{self, Rec};
use crate::plan::{self, Loaded};
use crate::runs;
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use std::path::{Path, PathBuf};
use writfold_core::guard::Fact;
use writfold_core::guard::require::{Looked, settled_fact, step_fact};

pub(crate) mod close;
mod fact;
use fact::fact;
mod checkpoint;
mod delivery;
mod fresh;
mod gates;
mod load;
pub(crate) mod needs;
mod prepared;
mod published;
mod records;
mod saw;
mod scope;
pub use saw::{REPORTS, Who};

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

/// One gate as it stands: whether it is met, and its line.
struct GateLine {
    id: String,
    met: bool,
    line: String,
    waived: Option<Waived>,
    /// The receipt or statement its standing rests on, when one does.
    basis: Option<String>,
}

/// The gate lines, the gates the plan owes (`None` without a plan), the
/// invalid filings, and the deliveries the plan owes (never counted here).
type Judged = (
    Vec<GateLine>,
    Option<Vec<String>>,
    usize,
    Vec<(String, String)>,
);

/// What every requirement is looked up in, gathered once.
struct Facts {
    run: Result<Rec, String>,
    /// The run the pointers name and the pointer that chose it.
    found: Option<crate::seat::Found>,
    /// The run's effective state (`open`, `closed`, …).
    state: String,
    subject: Result<Option<Subject>, String>,
    /// The judged gates; `None` until a rule asks.
    gates: Option<Result<Judged, String>>,
    /// `step.met` and `step.settled` (#79), judged together.
    step: Option<(Owed, Owed)>,
    /// `plan.fresh` (#377); `None` until a rule asks.
    fresh: Option<Owed>,
    /// The session's ledger (#186); `None` until a rule asks.
    saw: Option<saw::Seen>,
    /// The judged actor's type, for `agents`.
    actor_type: Option<String>,
    /// What the clone holds on no other machine (#243); `None` until asked.
    published: Option<crate::published::Publication>,
    prepared: Option<prepared::Found>,
    /// The run's delivery candidates and which are ready (#475).
    delivery: Option<delivery::Found>,
    /// Whether the subject is a declared repository (#248); `None` until a
    /// rule's `repos` asks.
    declared: Option<Fact>,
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

/// Evaluate each group of rules at its place, opening the KB once.
pub fn evaluate_at(
    ws: &Workspace,
    now: i64,
    groups: &[(Place, Vec<&Rule>)],
    who: &Who,
) -> Vec<(Evaluated, Context)> {
    let unknown = |why: String| -> Vec<(Evaluated, Context)> {
        let all = |rules: &[&Rule]| -> Evaluated {
            rules
                .iter()
                .map(|r| {
                    Some(
                        r.require
                            .iter()
                            .map(|_| Owed::of(Fact::Unknown, why.clone()))
                            .collect(),
                    )
                })
                .collect()
        };
        groups
            .iter()
            .map(|(_, rules)| (all(rules), Context::default()))
            .collect()
    };
    let tool = match GitTool::locate() {
        Ok(tool) => tool,
        Err(e) => return unknown(format!("cannot read the KB ({e})")),
    };
    let session = match Session::open(ws, Some(&tool), false, now) {
        Ok(session) => session,
        Err(e) => return unknown(format!("cannot read the KB ({e})")),
    };
    groups
        .iter()
        .map(|(place, rules)| {
            let facts = gather(&session, place, rules, who);
            let evaluated = judged(&facts, rules);
            let owes = (evaluated.iter().flatten().flatten()).any(|o| o.fact != Fact::Met);
            let others_open = match &facts.found {
                Some(f) if owes && f.level != "session" => runs::others_open(&session, &f.id),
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

fn gather(session: &Session<'_>, place: &Place, rules: &[&Rule], who: &Who) -> Facts {
    let found = match place {
        Place::At(cwd) => runs::found_at(session, cwd),
        Place::Unknown(_) => crate::seat::current(session.ws, &session.ws.seat).map(|(f, _)| f),
    };
    let run = match found.as_ref().map(|f| f.id.clone()) {
        None => Err(format!("no current KB run; {START}")),
        Some(id) => match query::record(&session.conn, &id) {
            Ok(Some(rec)) if rec.kind == "run" => Ok(rec),
            Ok(_) => Err(format!(
                "the current-run pointer names {id}, which is not a run in the KB; {START}"
            )),
            Err(e) => Err(format!("cannot read the KB ({e})")),
        },
    };
    let subject = records::subject_of(session, place, &run);
    let wants = |f: fn(&Require) -> bool| rules.iter().any(|r| r.require.iter().any(f));
    let state = run
        .as_ref()
        .map(|rec| runs::state(session, rec))
        .unwrap_or_default();
    let mut facts = Facts {
        run,
        found,
        state,
        subject,
        gates: None,
        step: None,
        fresh: None,
        saw: None,
        actor_type: who.actor_type.clone(),
        published: None,
        declared: None,
        prepared: None,
        delivery: None,
    };
    records::read(session, &mut facts, wants);
    if rules.iter().any(|r| scope::asks_declared(&r.repos))
        && let Ok(Some(s)) = &facts.subject
    {
        facts.declared = Some(scope::declared_fact(&session.ws.root, s));
    }
    if wants(|q| matches!(q, Require::Published)) {
        facts.published = session.ws.repo.as_ref().map(crate::published::read);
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
    if wants(|q| matches!(q, Require::PlanFresh)) {
        facts.fresh = Some(fresh::at(session, &facts, place));
    }
    if wants(|q| matches!(q, Require::StepMet | Require::StepSettled)) {
        facts.step = Some(step_at(session, &facts, place));
    }
    facts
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

/// Judge every defined gate of the run on the subject, as `gate status`.
fn judge(session: &Session<'_>, facts: &Facts) -> Result<Judged, String> {
    let rec = facts.run.as_ref().map_err(String::clone)?;
    let subject = match &facts.subject {
        Ok(Some(subject)) => subject,
        Ok(None) => return Err("no subject repository here".into()),
        Err(why) => return Err(why.clone()),
    };
    let git = session.git.as_ref().ok_or("gates need Git")?;
    let mut filings = Filings::read(&session.ws.root, &runs::dir(rec), &rec.id);
    let unread = |e: crate::error::KbError| format!("cannot judge the gates ({e})");
    let owed = plan::owed(session, rec).map_err(unread)?;
    filings.owed.records = owed.records;
    let report = status::judge(session, subject, &filings).map_err(unread)?;
    let rows = status::rows(git, subject, &report, &filings).map_err(unread)?;
    let lines = report
        .gates
        .iter()
        .map(|j| {
            let id = j.definition.id.clone();
            let next = rows
                .iter()
                .find(|r| r.id == id && r.status.as_deref() != Some("invalid"))
                .and_then(|r| r.more.iter().find(|m| m.label == "next"))
                .map(|m| format!("; next: {}", m.text))
                .unwrap_or_default();
            GateLine {
                line: format!("gate {id} [{}]{next}", super::super::gate::policy::shown(j)),
                met: j.met(),
                waived: super::waived::of(j),
                basis: basis(j),
                id,
            }
        })
        .collect();
    let invalid = filings.invalid() + report.problems.len();
    Ok((lines, owed.gates, invalid, owed.deliveries))
}

/// The receipt or statement a judged gate stands on.
fn basis(j: &crate::gate::status::Judged<'_>) -> Option<String> {
    use writfold_core::gate::Standing;
    match j.standing {
        Standing::Attested => j.statements.attested.map(|(f, _)| f.path.clone()),
        Standing::Waived => j.statements.waived.map(|(f, _)| f.path.clone()),
        Standing::Checked(_) => j.receipt.map(|(f, _)| f.path.clone()),
    }
}

/// The plan's current step: met when it owes nothing (or there is no
/// plan, or every step is closed).
/// A second `Looked` (kernel types carry no derives).
fn again(read: &Looked) -> Looked {
    match read {
        Looked::No => Looked::No,
        Looked::Failed => Looked::Failed,
        Looked::Read => Looked::Read,
    }
}

/// The same fact as `step.met` and `step.settled` would read it.
fn both(
    read: Looked,
    (planned, current, owed): (bool, bool, usize),
    spent: bool,
    text: String,
) -> (Owed, Owed) {
    let settled_text = match spent {
        true => "the current step is a spent loop: stop and report".to_owned(),
        false => text.clone(),
    };
    (
        Owed::of(step_fact(again(&read), planned, current, owed), text),
        Owed::of(
            settled_fact(read, planned, current, owed, spent),
            settled_text,
        ),
    )
}

/// For a loop step: whether it is spent, and the nudge's text naming the
/// loop's own next move ([`writfold_core::plan::round::next`]).
fn looping(
    graph: &plan::fold::Graph,
    step: &plan::fold::Step,
    (gates, met): (&[plan::judge::Gate], &[bool]),
    text: String,
) -> (bool, String) {
    use writfold_core::plan::round::{Exit, Next, exit, next};
    let Some(b) = plan::rounds::bounds(step) else {
        return (false, text);
    };
    let rounds = graph.rounds(step);
    let judged: Vec<bool> = gates.iter().map(plan::judge::Gate::judged).collect();
    let spent = matches!(exit(&b, rounds, met), Exit::Spent);
    match next(&b, rounds, met, &judged) {
        Next::Again => {
            let owes = text.split("; next:").next().unwrap_or_default();
            let again = format!(
                "next: writfold kb plan again (round {} of at most {})",
                rounds + 1,
                b.max
            );
            (spent, format!("{owes}; {again}"))
        }
        Next::Advance | Next::Judge(_) | Next::Report => (spent, text),
    }
}

fn step(session: &Session<'_>, facts: &Facts, cwd: &Path) -> (Owed, Owed) {
    let failed = |text: String| both(Looked::Failed, (true, true, 0), false, text);
    let rec = match &facts.run {
        Ok(rec) => rec,
        Err(why) => return both(Looked::No, (false, false, 0), false, why.clone()),
    };
    let loaded = match Loaded::open(session, Some(&rec.id), None, cwd) {
        Ok(loaded) => loaded,
        Err(e) => return failed(format!("cannot read the plan ({e})")),
    };
    let planned = loaded.graph.planned();
    let Some(at) = loaded.graph.current().filter(|_| planned) else {
        let current = loaded.graph.current().is_some();
        return both(Looked::Read, (planned, current, 0), false, String::new());
    };
    let judged = match loaded.judged(session) {
        Ok(Some(judged)) => judged,
        Ok(None) => return failed("no subject repository here to judge the step".into()),
        Err(e) => return failed(format!("cannot judge the step ({e})")),
    };
    let gates = judged.get(at).map(Vec::as_slice).unwrap_or_default();
    let owed: Vec<&plan::judge::Gate> = gates.iter().filter(|g| !g.met()).collect();
    let step = &loaded.graph.steps[at];
    let text = owed.first().map_or_else(String::new, |first| {
        format!(
            "step {} owes {}; {}",
            step.id,
            plan::show::listed(&owed),
            plan::show::next_or_why(first)
        )
    });
    let met: Vec<bool> = gates.iter().map(plan::judge::Gate::met).collect();
    let (spent, text) = looping(&loaded.graph, step, (gates, &met), text);
    both(Looked::Read, (true, true, owed.len()), spent, text)
}

/// `saw_since` and `saw_by` when a rule does not set them.
const DEFAULT_SAW: (Since, By) = (Since::Cut, By::Actor);
