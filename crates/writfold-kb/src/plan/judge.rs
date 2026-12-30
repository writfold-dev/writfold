//! Each plan step's gates, judged now. A repository or assessed gate
//! stands as `gate status` would judge it on the present bytes; a run-record gate is
//! judged against the run-record digest of the step's own window, so a
//! done step's run-record evidence keeps standing after later steps add
//! records. A delivery (`deliver:<mode>`) is judged on its candidate
//! ([`super::delivery`]). Only done steps and the current step are judged:
//! later steps owe nothing yet.
use super::fold::{Graph, Step};
use super::records::{self, Records};
use super::until::Began;
use crate::error::Result;
use crate::gate::capture::Inventory;
use crate::gate::status::{self, Filings, Judged};
use crate::gate::subject::Subject;
use crate::session::Session;
use writfold_core::gate::Standing;
use writfold_core::plan::{GateFact, fact_met};

/// One gate of one step, as it stands now.
pub struct Gate {
    pub id: String,
    /// `None` when the gate has no usable definition.
    pub standing: Option<Standing>,
    /// Statements behind a waiver, one per waived delivery obligation.
    pub waived: Vec<crate::gate::waived::Waived>,
    /// The receipt or statement that stands for it, if any.
    pub evidence: Option<String>,
    pub definition: String,
    pub content: String,
    /// Where to read the gate's instructions, when it names some.
    pub read: Option<String>,
    pub run_record: bool,
    /// The run-bound command for a defined gate or delivery, when actionable.
    pub command: Option<String>,
    pub class: String,
    pub counts: Option<(usize, usize)>,
    pub items: Vec<crate::emit::More>,
    /// Set when the gate is a delivery (`deliver:<mode>`).
    pub delivery: Option<super::delivery::Delivered>,
    /// The definition's `accept`, when written ([`crate::gate::def_accept`]).
    pub accept: Option<Vec<String>>,
    /// Present when two or more receipts of this gate did not see each other (#1818).
    pub conflict: Option<String>,
    /// Present when a done step's gate failed via a receipt the `done` did not see (#1775).
    pub unseen_fail: bool,
}

impl Gate {
    /// What the plan kernel decides on: no usable definition, or the standing.
    pub fn fact(&self) -> GateFact {
        match self.standing {
            None => GateFact::Undefined,
            Some(standing) => GateFact::Stands(
                standing,
                crate::gate::def_accept::policy(self.accept.as_deref()),
            ),
        }
    }

    /// Whether it has a verdict about the present bytes: it ran and did
    /// not pass, as opposed to open or stale (a loop's `next:`, #76).
    pub fn judged(&self) -> bool {
        matches!(
            self.standing,
            Some(writfold_core::gate::Standing::Checked(
                writfold_core::gate::State::Failed | writfold_core::gate::State::Unknown
            ))
        )
    }

    pub fn met(&self) -> bool {
        fact_met(&self.fact())
    }

    pub fn shown(&self) -> &'static str {
        self.standing.map_or("undefined", Standing::name)
    }

    /// The standing as shown in a list of what is owed: `waived, not
    /// accepted` when the gate's `accept` leaves out its met word.
    pub fn display(&self) -> String {
        match self.standing {
            Some(s) if s.met() && !self.met() => format!("{}, not accepted", s.name()),
            _ => self.shown().to_owned(),
        }
    }
}

/// The window digest of `step`: from where it began to where it ended,
/// or to now while it is open (`saw`-based when `saw` is recorded, #1775).
pub fn window(step: &Step, records: &Records) -> String {
    let now = records.baseline();
    records::digest_for(
        Some(&step.begin),
        step.end().unwrap_or(&now),
        step.saw_window(None).as_ref(),
        records,
    )
}

/// The evidence path of a judged gate: the statement that stands, else
/// the receipt (or Weft assessment) that decides its state, or a
/// checklist's newest covering row; and the content digest it is about.
fn evidence(j: &Judged<'_>) -> (Option<String>, String) {
    let said = match j.standing {
        Standing::Attested => j.statements.attested,
        Standing::Waived => j.statements.waived,
        Standing::Checked(_) => None,
    };
    if let Some((f, s)) = said {
        return (Some(f.path.clone()), s.content.clone());
    }
    if let Some((f, r)) = j.receipt {
        return (Some(f.path.clone()), r.scope.clone());
    }
    match &j.checklist {
        Some(view) => (view.newest().map(|f| f.path.clone()), view.content.clone()),
        None => (None, String::new()),
    }
}

fn undefined(id: &str) -> Gate {
    Gate {
        id: id.to_owned(),
        standing: None,
        waived: Vec::new(),
        evidence: None,
        definition: String::new(),
        content: String::new(),
        read: None,
        run_record: false,
        command: None,
        class: String::new(),
        counts: None,
        items: Vec::new(),
        delivery: None,
        accept: None,
        conflict: None,
        unseen_fail: false,
    }
}

/// Why an owed gate has no usable definition, when its file has errors:
/// `reason: <file> cannot be read: line 6: unknown key timout_seconds`.
fn unreadable(problems: &[crate::gate::def::Unusable], id: &str) -> Option<crate::emit::More> {
    let file = format!("{}/{id}.toml", crate::gate::def::DIR);
    let (_, problem) = problems.iter().find(|(_, p)| p.path == file)?;
    let first = problem.report.diagnostics.first()?;
    let line = first.at.map(|a| a.line);
    let at = line.map_or_else(String::new, |l| format!("line {l}: "));
    Some(crate::emit::More {
        label: "reason",
        text: format!(
            "{} cannot be read: {at}{}",
            first.file,
            first.message.replace('`', "")
        ),
        path: Some(first.file.clone()),
        line,
        ..crate::emit::More::default()
    })
}

fn gate(j: &Judged<'_>, repo: &str, detail: bool, run: &str) -> Gate {
    let (evidence, content) = evidence(j);
    let d = &j.definition;
    Gate {
        accept: d.accept.clone(),
        id: d.id.clone(),
        standing: Some(j.standing),
        waived: crate::gate::waived::of(j).into_iter().collect(),
        evidence,
        definition: d.digest.clone(),
        content,
        read: status::read_line(d, repo).and_then(|m| m.path),
        run_record: d.run_record(),
        command: j
            .checklist
            .as_ref()
            .and_then(crate::gate::checklist::next)
            .or_else(|| Some(status::command(d, run))),
        class: if detail {
            d.class.clone()
        } else {
            String::new()
        },
        counts: detail
            .then(|| j.checklist.as_ref().map(|v| v.counts()))
            .flatten(),
        items: if detail {
            j.checklist.as_ref().map_or_else(Vec::new, |v| {
                v.entries
                    .iter()
                    .map(crate::gate::checklist::item_line)
                    .collect()
            })
        } else {
            Vec::new()
        },
        delivery: None,
        conflict: (j.heads.len() > 1).then(|| crate::gate::head::conflict_summary(&j.heads)),
        unseen_fail: false,
    }
}

/// Judge the gates of every done step and of the current one; later steps
/// get an empty list. Repository and assessed gates are judged once, as
/// `gate status` judges them; run-record gates once per step, against the
/// step's own window. Needs the subject for any gate to stand.
pub fn steps(
    session: &Session<'_>,
    run_dir: &str,
    run: &str,
    graph: &Graph,
    subject: &Subject,
    records: &Records,
) -> Result<Vec<Vec<Gate>>> {
    judge_steps(
        session,
        run_dir,
        run,
        graph,
        subject,
        records,
        View::Summary,
    )
}

/// Like `steps`, with checklist continuations for detailed plan status.
pub fn steps_detailed(
    session: &Session<'_>,
    run_dir: &str,
    run: &str,
    graph: &Graph,
    subject: &Subject,
    records: &Records,
) -> Result<Vec<Vec<Gate>>> {
    judge_steps(
        session,
        run_dir,
        run,
        graph,
        subject,
        records,
        View::Detailed,
    )
}

enum View<'a> {
    Summary,
    Detailed,
    Again(&'a mut Vec<Began>),
}

/// Return the admission facts and the corresponding splice items together.
pub(super) fn exits(
    session: &Session<'_>,
    loaded: &super::Loaded,
    at: usize,
) -> Result<(Vec<GateFact>, Vec<Began>)> {
    let missing = || {
        crate::error::KbError::Refused(
            "no subject repository to judge the loop's gates: run inside one, or pass --repo DIR"
                .into(),
        )
    };
    let subject = loaded.subject.as_ref().ok_or_else(missing)?;
    let mut until = Vec::new();
    let all = judge_steps(
        session,
        &crate::runs::dir(&loaded.rec),
        &loaded.rec.id,
        &loaded.graph,
        subject,
        &loaded.records,
        View::Again(&mut until),
    )?;
    let gates = all.get(at).ok_or_else(missing)?;
    Ok((gates.iter().map(Gate::fact).collect(), until))
}

/// A run-record gate judged on its window: the content is the window,
/// receipt or not.
fn window_gate(
    (session, subject, commit): (&Session<'_>, &Subject, &writfold_domain::GitObjectId),
    (valid, filings): (
        &[(&crate::gate::receipt::Filed, &crate::gate::receipt::Receipt)],
        &Filings,
    ),
    (definition, digest): (&crate::gate::def::Definition, &str),
    detail: bool,
    run: &str,
) -> Gate {
    let d = definition.clone();
    let clock = crate::gate::pins::Clock::read(session);
    let present = crate::gate::premises::Present::read_for(
        session,
        [&d],
        (subject, commit),
        valid.iter().map(|(_, r)| *r),
    );
    let judged = status::judge_gate(d, valid, filings, &subject.name, digest, (&clock, &present));
    gate(&judged, &subject.name, detail, run)
}

/// Whether a done step's failing gate is decided by a receipt its `done`
/// records did not see (#1775).
fn is_unseen_fail(step: &Step, g: &Gate) -> bool {
    if step.dones.is_empty() {
        return false;
    }
    if !matches!(
        g.standing,
        Some(Standing::Checked(writfold_core::gate::State::Failed))
    ) {
        return false;
    }
    let Some(ev) = g.evidence.as_deref() else {
        return false;
    };
    let rel = ev
        .split_once("/gates/")
        .map(|(_, tail)| format!("gates/{tail}"));
    !step.dones.iter().any(|(_, d)| {
        d.met.iter().any(|m| m.evidence.as_deref() == Some(ev))
            || d.saw
                .iter()
                .any(|s| s == ev || rel.as_deref() == Some(s.as_str()))
    })
}

/// Judge a run-record gate across all `done` records of a closed step (or the
/// single open window when not yet done): a step is stale only when every
/// `done` record's window is unmet (#1775).
fn judge_window_gate(
    ctx: (&Session<'_>, &Subject, &writfold_domain::GitObjectId),
    filings: (
        &[(&crate::gate::receipt::Filed, &crate::gate::receipt::Receipt)],
        &Filings,
    ),
    (definition, step, records): (&crate::gate::def::Definition, &Step, &Records),
    (detail, run, default_digest): (bool, &str, &str),
) -> Gate {
    if step.dones.is_empty() {
        let mut g = window_gate(ctx, filings, (definition, default_digest), detail, run);
        g.content = default_digest.to_owned();
        return g;
    }
    let mut first: Option<Gate> = None;
    for (_, d) in &step.dones {
        let digest = records::digest_for(
            Some(&step.begin),
            &d.records,
            step.saw_window(Some(d)).as_ref(),
            records,
        );
        let mut g = window_gate(ctx, filings, (definition, &digest), detail, run);
        g.content = digest;
        if g.met() {
            return g;
        }
        if first.is_none() {
            first = Some(g);
        }
    }
    first.unwrap_or_else(|| undefined(&definition.id))
}

fn judge_steps(
    session: &Session<'_>,
    run_dir: &str,
    run: &str,
    graph: &Graph,
    subject: &Subject,
    records: &Records,
    mut view: View<'_>,
) -> Result<Vec<Vec<Gate>>> {
    let detail = matches!(view, View::Detailed);
    let mut filings = Filings::read(&session.ws.root, run_dir, run);
    filings.owed.gates = Some(graph.gates());
    let report = status::judge(session, subject, &filings)?;
    let root = &session.ws.root;
    let inventory = match view {
        View::Again(_) if report.complete => Inventory::read(root, subject),
        _ => None,
    };
    let valid = filings.parsed();
    let deliveries = super::delivery::Deliveries::read(&session.ws.root, run_dir, run, graph);
    let current = graph.current();
    let mut out = Vec::new();
    for (i, step) in graph.steps.iter().enumerate() {
        if step.done.is_none() && current != Some(i) {
            out.push(Vec::new());
            continue;
        }
        let digest = window(step, records);
        let mut gates = Vec::new();
        let mut add = |g: Gate, judged: Option<&Judged<'_>>| {
            if let View::Again(until) = &mut view
                && current == Some(i)
            {
                let witness = inventory.as_ref().and_then(|inventory| {
                    let j = judged?;
                    if report
                        .problems
                        .iter()
                        .any(|(_, p)| p.path == j.definition.path)
                    {
                        return None;
                    }
                    inventory.witness(root, j, g.evidence.as_deref()?)
                });
                until.push(Began::observed(&g, witness));
            }
            gates.push(g);
        };
        for id in &step.gates {
            if let Some(mode) = crate::deliver::step::mode_of(id) {
                add(deliveries.gate(session, step, mode, detail), None);
                continue;
            }
            if let Some(mode) = crate::deliver::step::posted_of(id) {
                add(deliveries.posted_gate(session, step, mode), None);
                continue;
            }
            let Some(j) = report.gates.iter().find(|j| &j.definition.id == id) else {
                let mut g = undefined(id);
                g.items.extend(unreadable(&report.problems, id));
                add(g, None);
                continue;
            };
            if !j.definition.run_record() {
                let mut g = gate(j, &subject.name, detail, run);
                g.unseen_fail = is_unseen_fail(step, &g);
                add(g, Some(j));
                continue;
            }
            let ctx = (session, subject, &report.snapshot.commit);
            let g = judge_window_gate(
                ctx,
                (&valid, &filings),
                (&j.definition, step, records),
                (detail, run, &digest),
            );
            add(g, None);
        }
        out.push(gates);
    }
    Ok(out)
}
