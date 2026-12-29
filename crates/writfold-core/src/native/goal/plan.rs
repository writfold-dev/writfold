//! A goal over the run's plan (#1651, `proofs/Calculus/GoalPlan.lean`,
//! RFC `docs/rfcs/2026-12-26-a-goal-holds-the-session.md`, amendment
//! "a goal over the run's plan").
//!
//! Pure, total kernel functions over closed types (every case written out,
//! no wildcard arms). `verdict` calls [`crate::policy::summary`] in place of
//! duplicating its cases. Called by nothing until wired (#1652).

use alloc::vec::Vec;

use crate::gate::{Standing, State};
use crate::guard::Fact;
use crate::policy::{self, Close, Facts, Summary};

/// One step of a plan as the fold gives it.
pub struct GoalPlanStep {
    /// The step's path (identifier).
    pub id: u64,
    /// How the step is closed (`policy::Close`).
    pub close: Close,
    /// Whether the step names at least one gate.
    pub gated: bool,
}

pub type Step = GoalPlanStep;

/// A plan as the fold and `policy::summary` give it.
pub struct GoalPlan {
    /// The plan folded to one order.
    pub read: bool,
    /// The run it is the plan of.
    pub run: u64,
    /// The steps of the plan, in order.
    pub steps: Vec<GoalPlanStep>,
    /// The run's policy facts (`policy::Facts`).
    pub facts: Facts,
}

pub type Plan = GoalPlan;

/// What the operator approved: the run, its steps, how many of them were
/// open, and the steps that name no gate, which the box named.
pub struct GoalPlanSnap {
    pub run: u64,
    pub ids: Vec<u64>,
    pub opens: usize,
    pub bare: Vec<u64>,
}

pub type Snap = GoalPlanSnap;

/// Whether `/goal plan` may be stated, and whether the host can end it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GoalPlanOffer {
    Unread,
    NoPlan,
    RunClosed,
    NothingOpen,
    NoCheck,
    Plan { by_host: bool },
}

pub type Offer = GoalPlanOffer;

/// What the plan says at a stop, against the approved snapshot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GoalPlanVerdict {
    Unknown,
    Changed,
    Owed(u64),
    Missing,
    Moved,
    Stale,
    Exceptions,
    Complete,
}

pub type Verdict = GoalPlanVerdict;

/// The place told to the model: `step index of total`, and the step id.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GoalPlanPlace {
    pub index: usize,
    pub total: usize,
    pub step: u64,
}

pub type Place = GoalPlanPlace;

/// Whether a step is open (every case written out).
pub fn is_open(st: &GoalPlanStep) -> bool {
    match st.close {
        Close::Open => true,
        Close::Passed => false,
        Close::Attested => false,
        Close::Waived => false,
        Close::Skipped => false,
    }
}

/// Whether a step closed on passing checks (every case written out).
pub fn is_passed(st: &GoalPlanStep) -> bool {
    match st.close {
        Close::Passed => true,
        Close::Open => false,
        Close::Attested => false,
        Close::Waived => false,
        Close::Skipped => false,
    }
}

/// Whether `id` occurs in `list`.
fn contains_id(list: &[u64], id: u64) -> bool {
    let mut i = 0;
    while i < list.len() {
        if list[i] == id {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether `id` is a step of `steps`.
fn has_step_id(steps: &[GoalPlanStep], id: u64) -> bool {
    let mut i = 0;
    while i < steps.len() {
        if steps[i].id == id {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether every approved step is still in the plan.
fn kept(s: &GoalPlanSnap, p: &GoalPlan) -> bool {
    let mut i = 0;
    while i < s.ids.len() {
        if !has_step_id(&p.steps, s.ids[i]) {
            return false;
        }
        i += 1;
    }
    true
}

/// Whether every step has a gate or was named as bare at the approval.
fn all_covered(s: &GoalPlanSnap, steps: &[GoalPlanStep]) -> bool {
    let mut i = 0;
    while i < steps.len() {
        if !steps[i].gated && !contains_id(&s.bare, steps[i].id) {
            return false;
        }
        i += 1;
    }
    true
}

/// The first open step's id, if any.
fn first_open_id(steps: &[GoalPlanStep]) -> Option<u64> {
    let mut i = 0;
    while i < steps.len() {
        if is_open(&steps[i]) {
            return Some(steps[i].id);
        }
        i += 1;
    }
    None
}

/// Whether any step is open and names a gate.
fn any_open_gated(steps: &[GoalPlanStep]) -> bool {
    let mut i = 0;
    while i < steps.len() {
        if is_open(&steps[i]) && steps[i].gated {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether every step is open or passed.
fn all_open_or_passed(steps: &[GoalPlanStep]) -> bool {
    let mut i = 0;
    while i < steps.len() {
        if !is_open(&steps[i]) && !is_passed(&steps[i]) {
            return false;
        }
        i += 1;
    }
    true
}

/// Extract the step close statuses for `policy::summary`.
fn closes_of(steps: &[GoalPlanStep]) -> Vec<Close> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < steps.len() {
        #[expect(
            clippy::needless_match,
            reason = "policy::Close carries no Copy/Clone derive for Charon"
        )]
        let close = match steps[i].close {
            Close::Open => Close::Open,
            Close::Passed => Close::Passed,
            Close::Attested => Close::Attested,
            Close::Waived => Close::Waived,
            Close::Skipped => Close::Skipped,
        };
        out.push(close);
        i += 1;
    }
    out
}

/// The steps the box names as having no check: every step of the plan
/// that names no gate, open or done.
pub fn named(p: &GoalPlan) -> Vec<u64> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < p.steps.len() {
        if !p.steps[i].gated {
            out.push(p.steps[i].id);
        }
        i += 1;
    }
    out
}

/// The approved snapshot of a plan.
pub fn snap(p: &GoalPlan) -> GoalPlanSnap {
    let mut step_ids = Vec::new();
    let mut opens = 0usize;
    let mut i = 0;
    while i < p.steps.len() {
        step_ids.push(p.steps[i].id);
        if is_open(&p.steps[i]) {
            opens += 1;
        }
        i += 1;
    }
    GoalPlanSnap {
        run: p.run,
        ids: step_ids,
        opens,
        bare: named(p),
    }
}

/// Whether `/goal plan` may be stated, and whether the host can end it.
pub fn offer(p: &GoalPlan) -> GoalPlanOffer {
    if !p.read {
        return GoalPlanOffer::Unread;
    }
    if p.steps.is_empty() {
        return GoalPlanOffer::NoPlan;
    }
    if p.facts.run_closed {
        return GoalPlanOffer::RunClosed;
    }
    if first_open_id(&p.steps).is_none() {
        return GoalPlanOffer::NothingOpen;
    }
    if !any_open_gated(&p.steps) {
        return GoalPlanOffer::NoCheck;
    }
    GoalPlanOffer::Plan {
        by_host: !p.facts.repinned && all_open_or_passed(&p.steps),
    }
}

/// The box is approved only if the plan is the one it showed.
pub fn approve(shown: u64, now: u64) -> bool {
    shown == now
}

/// What the plan says at a stop, against the steps the operator approved.
/// Delegates the closed-plan cases to [`policy::summary`].
pub fn verdict(s: &GoalPlanSnap, p: &GoalPlan) -> GoalPlanVerdict {
    if !p.read {
        return GoalPlanVerdict::Unknown;
    }
    if p.run != s.run {
        return GoalPlanVerdict::Unknown;
    }
    if !kept(s, p) {
        return GoalPlanVerdict::Changed;
    }
    if let Some(id) = first_open_id(&p.steps) {
        return GoalPlanVerdict::Owed(id);
    }
    let closes = closes_of(&p.steps);
    match policy::summary(&closes, &p.facts) {
        Summary::NoPlan => GoalPlanVerdict::Unknown,
        Summary::Incomplete => GoalPlanVerdict::Missing,
        Summary::ClosedIncomplete => GoalPlanVerdict::Missing,
        Summary::PolicyMoved => GoalPlanVerdict::Moved,
        Summary::CompleteStale => GoalPlanVerdict::Stale,
        Summary::CompleteWithExceptions => GoalPlanVerdict::Exceptions,
        Summary::Complete => {
            if all_covered(s, &p.steps) {
                GoalPlanVerdict::Complete
            } else {
                GoalPlanVerdict::Exceptions
            }
        }
    }
}

/// Core's fact for the goal's requirement.
pub fn fact(v: GoalPlanVerdict) -> Fact {
    match v {
        GoalPlanVerdict::Complete => Fact::Met,
        GoalPlanVerdict::Unknown => Fact::Unknown,
        GoalPlanVerdict::Changed => Fact::Unknown,
        GoalPlanVerdict::Owed(_) => Fact::Unmet,
        GoalPlanVerdict::Missing => Fact::Unmet,
        GoalPlanVerdict::Moved => Fact::Unmet,
        GoalPlanVerdict::Stale => Fact::Unmet,
        GoalPlanVerdict::Exceptions => Fact::Unmet,
    }
}

/// Whether the plan reaches the goal: the verdict's fact is `Met` and at
/// least one step stood open at the approval.
pub fn reached(s: &GoalPlanSnap, p: &GoalPlan) -> bool {
    let met = match fact(verdict(s, p)) {
        Fact::Met => true,
        Fact::Unmet => false,
        Fact::Unknown => false,
    };
    met && s.opens > 0
}

/// Whether a claim is put before the operator: only when every step is
/// closed and the plan is the one approved.
pub fn may_claim(v: GoalPlanVerdict) -> bool {
    match v {
        GoalPlanVerdict::Exceptions => true,
        GoalPlanVerdict::Stale => true,
        GoalPlanVerdict::Moved => true,
        GoalPlanVerdict::Complete => true,
        GoalPlanVerdict::Unknown => false,
        GoalPlanVerdict::Changed => false,
        GoalPlanVerdict::Owed(_) => false,
        GoalPlanVerdict::Missing => false,
    }
}

/// With no plan as the goal's check, a claim is judged as today.
pub fn claims(check: Option<&GoalPlanSnap>, p: &GoalPlan) -> bool {
    match check {
        None => true,
        Some(s) => may_claim(verdict(s, p)),
    }
}

/// The place the model is told: `step index of total` and the first open
/// step's id, or `None` when every step is closed.
pub fn told(p: &GoalPlan) -> Option<GoalPlanPlace> {
    let mut i = 0;
    while i < p.steps.len() {
        if is_open(&p.steps[i]) {
            return Some(GoalPlanPlace {
                index: i + 1,
                total: p.steps.len(),
                step: p.steps[i].id,
            });
        }
        i += 1;
    }
    None
}

/// For a goal, only a passing receipt about the present bytes counts.
pub fn passes(s: Option<Standing>) -> bool {
    match s {
        Some(Standing::Checked(State::Satisfied)) => true,
        Some(Standing::Checked(State::Open)) => false,
        Some(Standing::Checked(State::Stale)) => false,
        Some(Standing::Checked(State::Failed)) => false,
        Some(Standing::Checked(State::Unknown)) => false,
        Some(Standing::Attested) => false,
        Some(Standing::Waived) => false,
        None => false,
    }
}

/// A gate that could not be judged.
pub fn unsure(s: Option<Standing>) -> bool {
    match s {
        Some(Standing::Checked(State::Unknown)) => true,
        None => true,
        Some(Standing::Checked(State::Open)) => false,
        Some(Standing::Checked(State::Satisfied)) => false,
        Some(Standing::Checked(State::Stale)) => false,
        Some(Standing::Checked(State::Failed)) => false,
        Some(Standing::Attested) => false,
        Some(Standing::Waived) => false,
    }
}

/// The fact for `/goal gates` and `/goal gate:<id>`, over the gates the
/// goal names: met only when there is one and each stands `satisfied`.
pub fn gates_fact(standings: &[Option<Standing>]) -> Fact {
    if standings.is_empty() {
        return Fact::Unknown;
    }
    let mut all_pass = true;
    let mut all_pass_or_unsure = true;
    let mut i = 0;
    while i < standings.len() {
        if !passes(standings[i]) {
            all_pass = false;
            if !unsure(standings[i]) {
                all_pass_or_unsure = false;
            }
        }
        i += 1;
    }
    if all_pass {
        Fact::Met
    } else if all_pass_or_unsure {
        Fact::Unknown
    } else {
        Fact::Unmet
    }
}

#[cfg(test)]
mod tests;
