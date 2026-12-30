//! A goal holds the session (#1601, `proofs/Calculus/Goal.lean`,
//! RFC `docs/rfcs/2026-12-26-a-goal-holds-the-session.md`).
//!
//! Pure, total kernel functions over closed types (every case written out,
//! no wildcard arms). Called by nothing until wired (#1602–#1604).
use crate::guard::{Decision, Fact};

/// Who is behind an event, by the entrance it came through. Only
/// `Operator` is the person at the keys (or their own command line);
/// `Model` is the main agent's model.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Who {
    Operator,
    Model,
    Child,
    Host,
    File,
}

/// The evidence for a goal's check at one moment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Evidence {
    pub fact: Fact,
    /// Every receipt the fact rests on was filed after the goal's approval.
    pub fresh: bool,
}

/// A goal as the operator approved it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Goal {
    /// What can be run to say that the end is reached: a gate, or a command.
    /// `None` is a goal in words: nothing can be run, and only the operator's
    /// word ends it.
    pub check: Option<u64>,
    /// Model requests granted so far: the first approval and what was added.
    pub granted: u64,
    /// Model requests left.
    pub left: u64,
    /// The bound of refused stops in one turn, and of claims between two
    /// prompts of the operator.
    pub stops: u64,
    /// Claims the model may still put to the operator before the operator's
    /// next prompt.
    pub claims: u64,
    /// A claim is before the operator, unanswered.
    pub asking: bool,
}

/// How a goal ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GoalHow {
    /// Its check passed, on a receipt filed after its approval.
    Reached,
    /// The operator said that it is reached.
    Said,
    /// The operator dropped it.
    Dropped,
}

pub type How = GoalHow;

/// The goal state of a session.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GoalState {
    None,
    Open(Goal),
    Ended(GoalHow),
}

pub type State = GoalState;

/// An event that may change the goal state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GoalEvent {
    Set {
        check: Option<u64>,
        requests: u64,
        stops: u64,
    },
    More(u64),
    Finish {
        reached: bool,
    },
    Prompt,
    Answer {
        yes: bool,
    },
    Settle(u64),
    Witness(Evidence),
    Claim,
    Resume,
}

pub type Event = GoalEvent;

/// How the main agent's last turn ended, or that none has run since the
/// session was opened.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GoalEnded {
    Settled,
    Unsettled,
    Declined,
    Withheld,
    Interrupted,
    Failed,
    Spent,
    None,
}

pub type Ended = GoalEnded;

/// Why a session with an open goal stands still.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GoalReason {
    Allowance,
    EndedEarly,
    Declined,
    Withheld,
    Stopped,
    Failed,
    Resumed,
    Unwoken,
}

pub type Reason = GoalReason;

/// The one word for a session whose goal is open.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GoalWord {
    Working,
    Asking,
    Waiting,
    Held(GoalReason),
    Idle,
}

pub type Word = GoalWord;

/// Whether `w` is the operator. Every case is written out.
pub fn by_operator(w: Who) -> bool {
    match w {
        Who::Operator => true,
        Who::Model => false,
        Who::Child => false,
        Who::Host => false,
        Who::File => false,
    }
}

/// Whether `w` is the host. Every case is written out.
pub fn by_host(w: Who) -> bool {
    match w {
        Who::Host => true,
        Who::Operator => false,
        Who::Model => false,
        Who::Child => false,
        Who::File => false,
    }
}

/// Whether `w` is the main agent's model. Every case is written out.
pub fn by_main(w: Who) -> bool {
    match w {
        Who::Model => true,
        Who::Operator => false,
        Who::Child => false,
        Who::Host => false,
        Who::File => false,
    }
}

/// Whether the evidence shows a check passed: met, on receipts filed after
/// the approval.
pub fn proves(e: Evidence) -> bool {
    let met = match e.fact {
        Fact::Met => true,
        Fact::Unmet => false,
        Fact::Unknown => false,
    };
    met && e.fresh
}

/// Whether the evidence reaches this goal: it has a check, and the check
/// passed. A goal in words is reached by no evidence.
pub fn reaches(g: &Goal, e: Evidence) -> bool {
    let has_check = match g.check {
        Some(_) => true,
        None => false,
    };
    has_check && proves(e)
}

/// Construct a freshly approved open goal.
fn open_goal(check: Option<u64>, requests: u64, stops: u64) -> State {
    State::Open(Goal {
        check,
        granted: requests,
        left: requests,
        stops,
        claims: stops,
        asking: false,
    })
}

/// Step an already-open goal on one event.
fn step_open(g: Goal, w: Who, ev: Event) -> State {
    match ev {
        Event::Set { .. } => State::Open(g),
        Event::More(n) => {
            if by_operator(w) && n <= u64::MAX - g.granted && n <= u64::MAX - g.left {
                State::Open(Goal {
                    granted: g.granted + n,
                    left: g.left + n,
                    ..g
                })
            } else {
                State::Open(g)
            }
        }
        Event::Finish { reached } => {
            if by_operator(w) {
                State::Ended(if reached { How::Said } else { How::Dropped })
            } else {
                State::Open(g)
            }
        }
        Event::Prompt => {
            if by_operator(w) {
                State::Open(Goal {
                    claims: g.stops,
                    ..g
                })
            } else {
                State::Open(g)
            }
        }
        Event::Answer { yes } => {
            if by_operator(w) && g.asking {
                if yes {
                    State::Ended(How::Said)
                } else {
                    State::Open(Goal { asking: false, ..g })
                }
            } else {
                State::Open(g)
            }
        }
        Event::Settle(n) => {
            if by_host(w) {
                let left = if n <= g.left { n } else { g.left };
                State::Open(Goal { left, ..g })
            } else {
                State::Open(g)
            }
        }
        Event::Witness(e) => {
            if by_host(w) && reaches(&g, e) {
                State::Ended(How::Reached)
            } else {
                State::Open(g)
            }
        }
        Event::Claim => {
            if by_main(w) && !g.asking && g.claims > 0 {
                State::Open(Goal {
                    claims: g.claims - 1,
                    asking: true,
                    ..g
                })
            } else {
                State::Open(g)
            }
        }
        Event::Resume => {
            if by_host(w) {
                State::Open(Goal { asking: false, ..g })
            } else {
                State::Open(g)
            }
        }
    }
}

/// The goal after one event.
pub fn step(s: State, w: Who, ev: Event) -> State {
    match s {
        State::Open(g) => step_open(g, w, ev),
        State::None => match ev {
            Event::Set {
                check,
                requests,
                stops,
            } => {
                if by_operator(w) && requests > 0 {
                    open_goal(check, requests, stops)
                } else {
                    State::None
                }
            }
            Event::More(_)
            | Event::Finish { .. }
            | Event::Prompt
            | Event::Answer { .. }
            | Event::Settle(_)
            | Event::Witness(_)
            | Event::Claim
            | Event::Resume => State::None,
        },
        State::Ended(h) => match ev {
            Event::Set {
                check,
                requests,
                stops,
            } => {
                if by_operator(w) && requests > 0 {
                    open_goal(check, requests, stops)
                } else {
                    State::Ended(h)
                }
            }
            Event::Prompt => {
                if by_operator(w) {
                    State::None
                } else {
                    State::Ended(h)
                }
            }
            Event::More(_)
            | Event::Finish { .. }
            | Event::Answer { .. }
            | Event::Settle(_)
            | Event::Witness(_)
            | Event::Claim
            | Event::Resume => State::Ended(h),
        },
    }
}

/// The requests the root of a turn starts with: what the goal has left
/// while one is open, and the turn's own allowance otherwise.
pub fn fuel(s: &State, turn: u64) -> u64 {
    match s {
        State::Open(g) => g.left,
        State::None => turn,
        State::Ended(_) => turn,
    }
}

/// Whether the session holds open work that a goal waits for (#1840):
/// a marked background task, a handed-over child turn, or an open question.
pub fn has_open_work(marked_task: bool, handed_over: bool, open_question: bool) -> bool {
    marked_task || handed_over || open_question
}

/// Whether the goal refuses a turn's end.
pub fn owes(s: &State, e: Evidence, waiting: bool) -> bool {
    match s {
        State::Open(g) => !reaches(g, e) && !waiting && !g.asking,
        State::None => false,
        State::Ended(_) => false,
    }
}

/// The stop site's answer with the goal's word added.
pub fn stop(site: Decision, owed: bool) -> Decision {
    match (site, owed) {
        (Decision::Pass, true) => Decision::Deny,
        (Decision::Pass, false) => Decision::Pass,
        (Decision::Deny, true) => Decision::Deny,
        (Decision::Deny, false) => Decision::Deny,
        (Decision::Ask, true) => Decision::Ask,
        (Decision::Ask, false) => Decision::Ask,
    }
}

/// The bound of the one stop rule: the goal's number while one is open,
/// the plain one otherwise.
pub fn stops(s: &State, plain: u64) -> u64 {
    match s {
        State::Open(g) => g.stops,
        State::None => plain,
        State::Ended(_) => plain,
    }
}

/// What the goal says of a turn the host would start.
pub fn may_start(s: &State) -> bool {
    match s {
        State::Open(g) => g.left > 0 && !g.asking,
        State::None => true,
        State::Ended(_) => false,
    }
}

/// Whether a turn is started by the host: the task kernel decides, and the
/// goal can only forbid.
pub fn wake(task: bool, s: &State) -> bool {
    task && may_start(s)
}

/// Why a session with an open goal stands still.
pub fn reason(g: &Goal, last: Ended) -> Reason {
    if g.left == 0 {
        return Reason::Allowance;
    }
    match last {
        Ended::Settled => Reason::Unwoken,
        Ended::Unsettled => Reason::EndedEarly,
        Ended::Declined => Reason::Declined,
        Ended::Withheld => Reason::Withheld,
        Ended::Interrupted => Reason::Stopped,
        Ended::Failed => Reason::Failed,
        Ended::Spent => Reason::Allowance,
        Ended::None => Reason::Resumed,
    }
}

/// The word of a session whose goal is open.
pub fn said(g: &Goal, running: bool, asking: bool, wakes: bool, last: Ended) -> Word {
    if asking || g.asking {
        Word::Asking
    } else if running {
        Word::Working
    } else if wakes && g.left > 0 {
        Word::Waiting
    } else {
        Word::Held(reason(g, last))
    }
}

pub mod plan;

#[cfg(test)]
mod tests;
