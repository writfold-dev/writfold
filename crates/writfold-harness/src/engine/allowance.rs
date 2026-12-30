//! A turn's allowance of model requests (#1581): renewed by the operator's
//! word, said to the model before it ends, and its end said to everyone.
use super::Engine;
use crate::{
    event::{Command, Released, View},
    id::AgentId,
    turn::Ended,
};
use writfold_core::native::budget::{self, Budget, Verdict};

/// How many requests left the model is told of: ten, or a fifth of an
/// allowance below fifty.
fn low(allowance: u64) -> u64 {
    match allowance < 50 {
        true => allowance.saturating_div(5),
        false => 10,
    }
}

/// Why a spawn that names `asked` requests does not start when only `can`
/// of them could be given it of the `left` ones.
fn cut((verdict, can): (Verdict, u64), asked: u64, left: u64) -> Option<String> {
    let short = match verdict {
        Verdict::Granted => can < asked,
        Verdict::NoRequests => true,
        Verdict::NoDepth | Verdict::Full | Verdict::Overflow => false,
    };
    let next = match can {
        0 => "do this task yourself".to_owned(),
        _ => format!("ask for {can} or fewer, name no `requests`, or do this task yourself"),
    };
    short.then(|| {
        format!(
            "{asked} model requests were asked and {can} can be granted, with {left} left in this turn; next: {next}"
        )
    })
}

/// Why a child is not started: what its request names cannot be granted in
/// whole, or the budget kernel's verdict.
pub(super) fn unmet(
    granted: (budget::Verdict, u64),
    named: Option<u64>,
    left: u64,
    live: u8,
) -> Option<String> {
    if let Some(short) = named.and_then(|asked| cut(granted, asked, left)) {
        return Some(short);
    }
    let why = match granted.0 {
        budget::Verdict::Granted => return None,
        budget::Verdict::NoDepth => "no deeper level of children is allowed".to_owned(),
        budget::Verdict::Full => match live {
            8 => "eight children work; wait for one".to_owned(),
            other => format!("{other} children work; wait for one"),
        },
        budget::Verdict::Overflow => "the request account is full".to_owned(),
        budget::Verdict::NoRequests => {
            "no model request is left to give it; next: do this task yourself, or ask for fewer children at once"
                .to_owned()
        }
    };
    Some(why)
}

/// A background-task or handed-over wake starts a turn of the main agent
/// without resetting operator-prompt claim counts (#1604, #1840) and
/// without disturbing live child reservations (`budget::grant`, #1839).
pub(in crate::engine) fn renew_wake(engine: &mut Engine) {
    let allowance = engine.goal_wake_fuel();
    if let Some(state) = engine.agents.get_mut(&AgentId::MAIN)
        && state.parent.is_none()
    {
        if state.budget.live > 0 || state.budget.reserved > 0 {
            let add = allowance.saturating_sub(state.budget.fuel);
            let (next, ok) = budget::grant(state.budget, add);
            if ok {
                state.budget = next;
            }
        } else {
            state.budget = budget::root(allowance, budget::DEFAULT_DEPTH);
        }
        state.warned = false;
        engine.ran_out = false;
    }
}

impl Engine {
    /// The model requests a turn of the main agent may spend.
    pub fn allowance(&self) -> u64 {
        self.limits.root_fuel
    }

    /// The operator's word starts `agent`'s allowance again when it is the
    /// main agent; while a goal is open, `native::goal::fuel` keeps what the
    /// goal has left instead of resetting to a full turn (#1602). When
    /// children are live in the background, `budget::grant` tops up without
    /// forgetting live reservations (`fuel_conserved`, #1839).
    pub(super) fn renew(&mut self, agent: AgentId) {
        let allowance = if agent == AgentId::MAIN {
            self.goal_prompt_fuel()
        } else {
            self.allowance()
        };
        if let Some(state) = self.agents.get_mut(&agent)
            && state.parent.is_none()
        {
            if state.budget.live > 0 || state.budget.reserved > 0 {
                let add = allowance.saturating_sub(state.budget.fuel);
                let (next, ok) = budget::grant(state.budget, add);
                if ok {
                    state.budget = next;
                }
            } else {
                state.budget = budget::root(allowance, budget::DEFAULT_DEPTH);
            }
            state.warned = false;
            self.ran_out = false;
        }
    }

    /// With the request that leaves few: tell the agent's model, once a turn
    /// (#1581, #1910).
    pub(super) fn warn_low(&mut self, agent: AgentId, left: Budget, out: &mut Vec<Command>) {
        let mark = if agent == AgentId::MAIN {
            let basis = self.goal_granted().unwrap_or_else(|| self.allowance());
            low(basis)
        } else if left.granted > 1 {
            low(left.granted).max(1)
        } else {
            0
        };
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        if state.warned || left.fuel == 0 || left.fuel > mark {
            return;
        }
        state.warned = true;
        let unit = if left.fuel == 1 {
            "model request"
        } else {
            "model requests"
        };
        let text = format!(
            "{} {unit} left in this turn: bring the work to a state you can report, and say what is left",
            left.fuel
        );
        let source = "requests".to_owned();
        state.released.push(Released::Note {
            source: source.clone(),
            text: text.clone(),
        });
        out.push(Command::Show(View::Injected {
            agent,
            source,
            text,
        }));
    }

    /// The requests the main agent has left, for a reader of a journal that
    /// says of no turn that it ran out (#1586).
    pub fn requests_left(&self) -> u64 {
        let main = self.agents.get(&AgentId::MAIN);
        main.map_or(0, |state| state.budget.fuel)
    }

    /// The main turn ends `how`: settle remaining fuel into an open goal
    /// (#1602), and if nothing was left say so before its end.
    pub(super) fn note_ran_out(&mut self, agent: AgentId, how: Ended, out: &mut Vec<Command>) {
        self.goal_settle(agent);
        let Some(state) = self.agents.get(&agent) else {
            return;
        };
        // Only a turn that wanted to go on: an answer that took the last
        // request is an answer.
        let out_of = how == Ended::Interrupted && state.spent;
        if agent != AgentId::MAIN || !out_of {
            return;
        }
        self.ran_out = true;
        let shown = self.goal_granted().unwrap_or_else(|| self.allowance());
        out.push(Command::Show(View::OutOfRequests(shown)));
    }
}
