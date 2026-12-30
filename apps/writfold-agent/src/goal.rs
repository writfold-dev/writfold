//! The session's goal (#1600, #1602, #1603, #1652): what holds a turn to
//! the operator's stated end, wired to Core's proved [`native::goal`] and
//! [`native::goal::plan`] kernels.
use std::path::Path;
use std::sync::{
    Arc, Mutex, MutexGuard, PoisonError,
    atomic::{AtomicBool, Ordering},
};
use writfold_core::guard::Fact;
use writfold_core::native::goal::plan::GoalPlanSnap;
use writfold_core::native::goal::{
    self as gk, Event as GoalEvent, Evidence, State as GoalState, Who,
};

mod stop;
use writfold_harness::{
    did::Did,
    event::{Event, View},
    id::AgentId,
    question::{Choice, Question},
    tool::{Call, Kind, Outcome, Status},
};
use writfold_harness_view::goal::{Check, END, MORE, PlanSnap, SET, Stated};
use writfold_kb::plan::goal_check::{self, id_hash};
use writfold_kb::workspace::Workspace;

/// The claim's two options, the typed one aside.
const YES: (&str, &str) = ("Yes, it is reached", "the goal ends");
const NO: (&str, &str) = ("No, go on", "the work continues");

/// The box of the model's claim: the question is its reason, and the options
/// are the host's.
pub fn claim(reason: &str) -> Question {
    Question {
        text: reason.to_owned(),
        options: [YES, NO]
            .map(|(label, says)| (label.to_owned(), says.to_owned()))
            .to_vec(),
        many: false,
        typed: true,
        grant: false,
        claim: true,
    }
}

/// Whether a call is the model's claim that the goal is reached.
pub fn claims(call: &Call) -> bool {
    call.kind == Kind::Ask
        && Question::parse(&call.subject, &call.args).is_some_and(|question| question.claim)
}

/// How a goal ended.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum How {
    /// The command passed in this call, the main agent's last.
    Passed(u64),
    /// The target gate(s) passed on fresh receipts filed after approval (#1603).
    Gates(String),
    /// The run's plan closed with its checks as approved (#1652).
    Plan(String),
    Said,
    Dropped,
}

/// What happened to the goal: a line of the journal and a row of the screen.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Happened {
    /// `starts`: the approval's own prompt follows.
    Set {
        stated: Stated,
        starts: bool,
    },
    /// `/goal more N` added `N` model requests (#1602).
    More(u64),
    /// Synced journal record of remaining requests before a request leaves (#1602).
    Left(u64),
    Ended(How),
}

impl Happened {
    /// The row the transcript shows for it.
    pub fn view(&self) -> Option<View> {
        let (source, text) = match self {
            Happened::Set { stated, .. } => (SET, stated.encode()),
            Happened::More(added) => (MORE, added.to_string()),
            Happened::Left(_) => return None,
            Happened::Ended(How::Passed(call)) => (END, format!("passed {call}")),
            Happened::Ended(How::Gates(detail)) => (END, format!("gates {detail}")),
            Happened::Ended(How::Plan(detail)) => (END, format!("plan {detail}")),
            Happened::Ended(How::Said) => (END, "said".to_owned()),
            Happened::Ended(How::Dropped) => (END, "dropped".to_owned()),
        };
        Some(View::Injected {
            agent: AgentId::MAIN,
            source: source.to_owned(),
            text,
        })
    }
}

/// The command's last run, and what returned after it.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Witness {
    pub(super) ran: Option<(u64, Option<i32>, bool)>,
    pub(super) after: Option<u64>,
    pub(super) elsewhere: Option<u64>,
}

impl Witness {
    fn came(&mut self, record: u64) {
        if self.ran.is_some() {
            self.after.get_or_insert(record);
        }
    }
}

#[derive(Debug)]
pub(super) struct State {
    pub(super) kernel: GoalState,
    pub(super) open: Option<Stated>,
    pub(super) witness: Witness,
    pub(super) handed_over: bool,
    yes: Option<u64>,
    happened: Vec<Happened>,
}

impl Default for State {
    fn default() -> Self {
        State {
            kernel: GoalState::None,
            open: None,
            witness: Witness::default(),
            handed_over: false,
            yes: None,
            happened: Vec::new(),
        }
    }
}

/// Why a turn's end is refused.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Owed {
    pub words: String,
    pub why: String,
    pub ways: String,
}

pub fn check_id(stated: &Stated) -> Option<u64> {
    match stated.effective_check() {
        Check::Words => None,
        Check::Command(cmd) => Some(id_hash(&cmd)),
        Check::Gate(id) => Some(id_hash(&format!("gate:{id}"))),
        Check::Gates => Some(id_hash("gates")),
        Check::Plan => Some(id_hash("plan")),
    }
}

pub fn to_kernel_snap(snap: &PlanSnap) -> GoalPlanSnap {
    GoalPlanSnap {
        run: id_hash(&snap.run),
        ids: snap.ids.iter().map(|s| id_hash(s)).collect(),
        opens: snap.opens,
        bare: snap.bare.iter().map(|s| id_hash(s)).collect(),
    }
}

/// The goal of one session.
#[derive(Clone, Debug, Default)]
pub struct Shared(Arc<Mutex<State>>, Arc<AtomicBool>);

impl Shared {
    pub(super) fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn flag(&self) -> Arc<AtomicBool> {
        self.1.clone()
    }

    pub fn open(&self) -> Option<Stated> {
        self.state().open.clone()
    }

    pub fn granted_and_left(&self) -> Option<(u64, u64)> {
        match self.state().kernel {
            GoalState::Open(g) => Some((g.granted, g.left)),
            GoalState::None | GoalState::Ended(_) => None,
        }
    }

    /// Restore an open goal from a resumed session's journal (#1602).
    pub fn restore(&self, stated: Option<Stated>) {
        self.restore_with_left(stated, None);
    }

    /// Restore an open goal and its last synced remaining request count (#1602).
    pub fn restore_with_left(&self, stated: Option<Stated>, left: Option<u64>) {
        self.1.store(stated.is_some(), Ordering::SeqCst);
        let mut state = self.state();
        state.kernel = match &stated {
            Some(s) => {
                let opened = gk::step(
                    GoalState::None,
                    Who::Operator,
                    GoalEvent::Set {
                        check: check_id(s),
                        requests: s.granted(),
                        stops: s.stop_bound(),
                    },
                );
                let settled = match left {
                    Some(n) => gk::step(opened, Who::Host, GoalEvent::Settle(n)),
                    None => opened,
                };
                gk::step(settled, Who::Host, GoalEvent::Resume)
            }
            None => GoalState::None,
        };
        state.open = stated;
    }

    /// The operator approved a goal. A second changes nothing.
    pub fn set(&self, stated: Stated, starts: bool) -> Option<Happened> {
        let mut state = self.state();
        if state.open.is_some() {
            return None;
        }
        state.kernel = gk::step(
            state.kernel,
            Who::Operator,
            GoalEvent::Set {
                check: check_id(&stated),
                requests: stated.granted(),
                stops: stated.stop_bound(),
            },
        );
        state.open = Some(stated.clone());
        self.1.store(true, Ordering::SeqCst);
        (state.witness, state.yes) = (Witness::default(), None);
        Some(Happened::Set { stated, starts })
    }

    /// `/goal more N`: add `added` model requests to the open goal (#1602).
    pub fn more(&self, added: u64) -> Option<Happened> {
        if added == 0 {
            return None;
        }
        let mut state = self.state();
        state.open.as_ref()?;
        let next = gk::step(state.kernel, Who::Operator, GoalEvent::More(added));
        state.kernel = next;
        if let (GoalState::Open(g), Some(open)) = (next, state.open.as_mut()) {
            open.requests = g.granted;
        }
        Some(Happened::More(added))
    }

    /// Update whether the session currently owns a live handed-over child turn (#1840).
    pub fn set_handed_over(&self, active: bool) {
        self.state().handed_over = active;
    }

    /// Update remaining requests tracked alongside the engine.
    pub fn settle_left(&self, left: u64) {
        let mut state = self.state();
        state.kernel = gk::step(state.kernel, Who::Host, GoalEvent::Settle(left));
    }

    /// The operator, or a passing check, ended the goal.
    pub fn end(&self, how: How) -> Option<Happened> {
        let mut state = self.state();
        state.open.take()?;
        let (who, ev) = match &how {
            How::Said => (Who::Operator, GoalEvent::Finish { reached: true }),
            How::Dropped => (Who::Operator, GoalEvent::Finish { reached: false }),
            How::Passed(_) | How::Gates(_) | How::Plan(_) => (
                Who::Host,
                GoalEvent::Witness(Evidence {
                    fact: Fact::Met,
                    fresh: true,
                }),
            ),
        };
        state.kernel = gk::step(state.kernel, who, ev);
        self.1.store(false, Ordering::SeqCst);
        Some(Happened::Ended(how))
    }

    pub fn keep(&self, happened: Happened) {
        self.state().happened.push(happened);
    }

    pub fn happened(&self) -> Vec<Happened> {
        std::mem::take(&mut self.state().happened)
    }

    pub fn applied(&self, event: &Event) {
        if let Event::OperatorChose { request, choice } = event {
            let mut state = self.state();
            if matches!(choice, Choice::Picks(picks) if picks.as_slice() == [1]) {
                state.yes = Some(request.0);
            } else if state.yes == Some(request.0) {
                state.yes = None;
            }
        }
    }

    pub fn prompted(&self) {
        let mut state = self.state();
        state.witness = Witness::default();
        state.kernel = gk::step(state.kernel, Who::Operator, GoalEvent::Prompt);
    }

    pub fn returned(&self, record: u64, call: &Call, outcome: Option<&Outcome>, home: bool) {
        let request = outcome
            .and_then(|done| done.receipt.source.as_deref())
            .and_then(|source| source.strip_prefix("operator:ask#"))
            .and_then(|number| number.parse::<u64>().ok());
        let said = {
            let mut state = self.state();
            let Some(stated) = &state.open else {
                return;
            };
            let cmd = match stated.effective_check() {
                Check::Command(cmd) => Some(cmd),
                _ => None,
            };
            let line = call.kind == Kind::Shell && cmd.as_deref() == Some(call.subject.as_str());
            if line && home {
                let exit = outcome.and_then(exit);
                let ok = exit == Some(0) && outcome.is_some_and(|done| done.status == Status::Ok);
                state.witness = Witness {
                    ran: Some((record, exit, ok)),
                    ..Witness::default()
                };
            } else {
                state.witness.came(record);
                if line {
                    state.witness.elsewhere = Some(record);
                }
            }
            claims(call) && request.is_some() && request == state.yes.take()
        };
        if said && let Some(ended) = self.end(How::Said) {
            self.keep(ended);
        }
    }

    pub fn child_returned(&self, record: u64) {
        self.state().witness.came(record);
    }

    /// Check whether a plan goal allows a model claim right now (#1652).
    /// Returns `Err(reason)` if an open step forbids claiming (so `claims`
    /// is NOT decremented and no box is shown).
    pub fn plan_claim_check(&self, ws: &Workspace, cwd: &Path, now: i64) -> Result<(), String> {
        let Some(stated) = self.open() else {
            return Ok(());
        };
        if stated.effective_check() != Check::Plan {
            return Ok(());
        }
        let Some(snap) = &stated.plan_snap else {
            return Ok(());
        };
        let folded = goal_check::fold_plan(ws, cwd, stated.run.as_deref(), now);
        let ksnap = to_kernel_snap(snap);
        if folded.may_claim(Some(&ksnap)) {
            Ok(())
        } else {
            Err(format!(
                "cannot claim the plan goal yet: {}",
                folded.verdict_sentence(&ksnap)
            ))
        }
    }

    pub fn note(&self) -> Option<String> {
        let stated = self.open()?;
        Some(format!(
            "the operator's goal for this session: {}\nwhile it is open your turn does not end by \
             answering. {}",
            stated.shown(),
            stop::ways(&stated)
        ))
    }
}

fn exit(done: &Outcome) -> Option<i32> {
    done.did.iter().find_map(|did| match did {
        Did::Exit(code) => *code,
        _ => None,
    })
}

#[cfg(test)]
mod tests;
