//! Engine-hosted `wait`, `stop`, and `hand_over` calls (#1839, #1840).
use super::{
    AgentState, TurnOwner, WaitingCall, close_agent, cont::parse_wait_args, format_result_notice,
};
use crate::{
    engine::{Engine, agents::report},
    event::{Command, View},
    id::AgentId,
    tool::{Call, Status},
};
use writfold_core::native::{
    budget,
    wait::{self, Answer, Refusal, Stage, Target},
};

/// Build the kernel `Target` list for `wait` from a list of agent IDs.
fn targets_for(engine: &Engine, ids: &[AgentId]) -> Vec<Target> {
    ids.iter()
        .map(|&id| match engine.agents.get(&id) {
            Some(s) => {
                let owner = match s.life.owner {
                    Some(TurnOwner::Turn(p) | TurnOwner::Call(p, _)) => u64::from(p.0),
                    Some(TurnOwner::Session) => u64::from(AgentId::MAIN.0),
                    None => u64::MAX,
                };
                let stage = if s.life.state == AgentState::Working {
                    Stage::Live
                } else if s.life.last_result.as_ref().is_some_and(|r| !r.told) {
                    Stage::EndedUntold
                } else {
                    Stage::Told
                };
                Target {
                    id: u64::from(id.0),
                    owner,
                    stage,
                }
            }
            None => Target {
                id: u64::from(id.0),
                owner: u64::MAX,
                stage: Stage::Told,
            },
        })
        .collect()
}

/// Execute `wait(handles, seconds)` through `native::wait::decide` (#1839).
pub(crate) fn wait_call(engine: &mut Engine, call: &Call, out: &mut Vec<Command>) {
    let (names, seconds) = match parse_wait_args(&call.args) {
        Ok(v) => v,
        Err(why) => return engine.returned(call.id, report(Status::Error, why), out),
    };
    let mut ids = Vec::with_capacity(names.len());
    let mut missing = false;
    for addr in &names {
        match engine.at_address(addr).first().map(|(id, _)| *id) {
            Some(id) => ids.push(id),
            None => {
                missing = true;
                ids.push(AgentId(u32::MAX));
            }
        }
    }
    let targets = targets_for(engine, &ids);
    let has_deadline = seconds.is_some();
    let due = seconds == Some(0);
    let woken = engine.mail.waiting(call.agent) > 0
        || (call.agent == AgentId::MAIN && !engine.waiting.is_empty());
    let ans = wait::decide(u64::from(call.agent.0), &targets, has_deadline, due, woken);
    if missing && matches!(ans, Answer::Refused(Refusal::NotOwner)) {
        return engine.returned(
            call.id,
            report(
                Status::Error,
                "wait: only the owner may wait for a handle".into(),
            ),
            out,
        );
    }
    let deadline_ms = seconds.map(|s| engine.now_ms().saturating_add(s.saturating_mul(1000)));
    apply_wait_answer(engine, call.agent, call.id, ids, deadline_ms, ans, out);
}

fn apply_wait_answer(
    engine: &mut Engine,
    agent: AgentId,
    call_id: crate::id::CallId,
    ids: Vec<AgentId>,
    deadline_ms: Option<u64>,
    ans: Answer,
    out: &mut Vec<Command>,
) {
    match ans {
        Answer::Refused(Refusal::EmptyWithoutDeadline) => engine.returned(
            call_id,
            report(
                Status::Error,
                "wait: empty `handles` requires `seconds`".into(),
            ),
            out,
        ),
        Answer::Refused(Refusal::NotOwner) => engine.returned(
            call_id,
            report(
                Status::Error,
                "wait: only the owner may wait for a handle".into(),
            ),
            out,
        ),
        Answer::NothingToWaitFor => engine.returned(
            call_id,
            report(Status::Ok, "nothing to wait for".into()),
            out,
        ),
        Answer::Woken => engine.returned(call_id, report(Status::Ok, "woken".into()), out),
        Answer::Due => engine.returned(call_id, report(Status::Ok, "due".into()), out),
        Answer::Ended(raw_id) => {
            let child = AgentId(u32::try_from(raw_id).unwrap_or(0));
            let text = if let Some(s) = engine.agents.get_mut(&child) {
                let addr = s.address.clone();
                if let Some(r) = s.life.last_result.as_mut() {
                    r.told_via_call = Some(call_id);
                    format_result_notice(&addr, r)
                } else {
                    format!("ended {addr}")
                }
            } else {
                "ended".into()
            };
            engine.returned(call_id, report(Status::Ok, text), out);
        }
        Answer::Waiting => {
            if let Some(state) = engine.agents.get_mut(&agent) {
                state.life.waiting_call = Some(WaitingCall {
                    call_id,
                    targets: ids,
                    deadline_ms,
                    woken: false,
                });
            }
        }
    }
}

/// Re-evaluate a parked `wait` call (when a target ends, mail arrives, or time ticks).
pub(crate) fn recheck_wait(engine: &mut Engine, waiter: AgentId, out: &mut Vec<Command>) {
    let Some(parked) = engine
        .agents
        .get(&waiter)
        .and_then(|s| s.life.waiting_call.clone())
    else {
        return;
    };
    let targets = targets_for(engine, &parked.targets);
    let has_deadline = parked.deadline_ms.is_some();
    let due = parked.deadline_ms.is_some_and(|at| at <= engine.now_ms());
    let woken = parked.woken
        || engine.mail.waiting(waiter) > 0
        || (waiter == AgentId::MAIN && !engine.waiting.is_empty());
    let ans = wait::decide(u64::from(waiter.0), &targets, has_deadline, due, woken);
    if ans == Answer::Waiting {
        return;
    }
    if let Some(state) = engine.agents.get_mut(&waiter) {
        state.life.waiting_call = None;
    }
    apply_wait_answer(
        engine,
        waiter,
        parked.call_id,
        parked.targets,
        parked.deadline_ms,
        ans,
        out,
    );
}

/// Wake any parked `wait` call on `waiter` when a message arrives in its queue.
pub(crate) fn notify_waiter_woken(engine: &mut Engine, waiter: AgentId, out: &mut Vec<Command>) {
    if let Some(state) = engine.agents.get_mut(&waiter)
        && let Some(parked) = state.life.waiting_call.as_mut()
    {
        parked.woken = true;
    }
    recheck_wait(engine, waiter, out);
}

/// Earliest active `wait` deadline across all agents, for `clock::expires_beside`.
pub(crate) fn next_wait_deadline(engine: &Engine) -> Option<u64> {
    let wait_min = engine
        .agents
        .values()
        .filter_map(|s| s.life.waiting_call.as_ref().and_then(|w| w.deadline_ms))
        .min();
    let turn_min = engine
        .agents
        .values()
        .filter(|s| s.life.state == AgentState::Working)
        .filter_map(|s| s.life.turn_deadline_ms)
        .min();
    match (wait_min, turn_min) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// Expire parked `wait` deadlines and `spawn` `seconds` deadlines on `tick`.
pub(crate) fn expire_waits(engine: &mut Engine, out: &mut Vec<Command>) {
    let now = engine.now_ms();
    let expired_turns: Vec<AgentId> = engine
        .agents
        .iter()
        .filter(|(_, s)| {
            s.life.state == AgentState::Working
                && s.life.turn_deadline_ms.is_some_and(|at| at <= now)
        })
        .map(|(id, _)| *id)
        .collect();
    for child in expired_turns {
        engine.interrupt(child, out);
    }
    let waiters: Vec<AgentId> = engine
        .agents
        .iter()
        .filter(|(_, s)| {
            s.life
                .waiting_call
                .as_ref()
                .and_then(|w| w.deadline_ms)
                .is_some_and(|at| at <= now)
        })
        .map(|(id, _)| *id)
        .collect();
    for waiter in waiters {
        recheck_wait(engine, waiter, out);
    }
}

/// Execute `stop(agent)` (#1839): only the owner may stop; bounded and does
/// not release the child's result directly (it comes once via `wait` or notice).
pub(crate) fn stop_call(engine: &mut Engine, call: &Call, out: &mut Vec<Command>) {
    let Some((child, _)) = engine.at_address(&call.subject).into_iter().next() else {
        return engine.returned(
            call.id,
            report(Status::Error, format!("stop: no agent at {}", call.subject)),
            out,
        );
    };
    let owner = engine.agents.get(&child).and_then(|s| match s.life.owner {
        Some(TurnOwner::Turn(p) | TurnOwner::Call(p, _)) => Some(p),
        Some(TurnOwner::Session) => Some(AgentId::MAIN),
        None => s.life.spawner,
    });
    let owner_id = owner.map_or(u64::MAX, |p| u64::from(p.0));
    if !wait::may_control(u64::from(call.agent.0), owner_id) {
        return engine.returned(
            call.id,
            report(
                Status::Error,
                format!("stop: only the owner may stop {}", call.subject),
            ),
            out,
        );
    }
    let working = engine
        .agents
        .get(&child)
        .is_some_and(|s| s.life.state == AgentState::Working);
    if working {
        engine.interrupt(child, out);
    }
    close_agent(engine, child, out);
    engine.returned(
        call.id,
        report(Status::Ok, format!("stopped {}", call.subject)),
        out,
    );
}

/// Execute `hand_over(agent)` (#1840): main hands a live child turn to the
/// session; a child hands a live grandchild turn up one level to its owner,
/// moving the fuel reservation through `native::budget::hand_over`.
pub(crate) fn hand_over_call(engine: &mut Engine, call: &Call, out: &mut Vec<Command>) {
    let Some((child, _)) = engine.at_address(&call.subject).into_iter().next() else {
        return engine.returned(
            call.id,
            report(
                Status::Error,
                format!("hand_over: no agent at {}", call.subject),
            ),
            out,
        );
    };
    let (working, cur_owner, kid_budget) = match engine.agents.get(&child) {
        Some(s) => (s.life.state == AgentState::Working, s.life.owner, s.budget),
        None => return,
    };
    let owner_id = match cur_owner {
        Some(TurnOwner::Turn(p)) => u64::from(p.0),
        _ => u64::MAX,
    };
    if !wait::may_control(u64::from(call.agent.0), owner_id) {
        return engine.returned(
            call.id,
            report(
                Status::Error,
                format!(
                    "hand_over: only the owner of a live turn may hand over {}",
                    call.subject
                ),
            ),
            out,
        );
    }
    if !working {
        return engine.returned(
            call.id,
            report(
                Status::Error,
                format!("hand_over: {} is not running a live turn", call.subject),
            ),
            out,
        );
    }
    if call.agent == AgentId::MAIN {
        if let Some(s) = engine.agents.get_mut(&child) {
            s.life.owner = Some(TurnOwner::Session);
            s.life.budget_owner = Some(AgentId::MAIN);
        }
        out.push(Command::Show(View::Notice {
            agent: AgentId::MAIN,
            text: format!("handed over {} to the session", call.subject),
        }));
        return engine.returned(
            call.id,
            report(
                Status::Ok,
                format!("handed over {} to the session", call.subject),
            ),
            out,
        );
    }
    hand_over_up(engine, call, child, kid_budget, out);
}

fn hand_over_up(
    engine: &mut Engine,
    call: &Call,
    child: AgentId,
    kid_budget: budget::Budget,
    out: &mut Vec<Command>,
) {
    let Some(new_owner) = engine
        .agents
        .get(&call.agent)
        .and_then(|s| s.life.budget_owner.or(s.life.spawner))
    else {
        return engine.returned(
            call.id,
            report(
                Status::Error,
                "hand_over: caller has no owner to hand up to".into(),
            ),
            out,
        );
    };
    let (Some(from_b), Some(to_b)) = (
        engine.agents.get(&call.agent).map(|s| s.budget),
        engine.agents.get(&new_owner).map(|s| s.budget),
    ) else {
        return;
    };
    let (from_next, to_next, ok) = budget::hand_over(from_b, to_b, kid_budget, engine.limits.live);
    if !ok {
        return engine.returned(
            call.id,
            report(
                Status::Error,
                format!(
                    "hand_over: cannot move {}'s reservation up to parent",
                    call.subject
                ),
            ),
            out,
        );
    }
    if let Some(s) = engine.agents.get_mut(&call.agent) {
        s.budget = from_next;
    }
    if let Some(s) = engine.agents.get_mut(&new_owner) {
        s.budget = to_next;
    }
    if let Some(s) = engine.agents.get_mut(&child) {
        s.life.owner = Some(TurnOwner::Turn(new_owner));
        s.life.budget_owner = Some(new_owner);
    }
    let up_addr = engine
        .agents
        .get(&new_owner)
        .map_or_else(|| "main".to_owned(), |s| s.address.clone());
    engine.returned(
        call.id,
        report(
            Status::Ok,
            format!("handed over {} to {up_addr}", call.subject),
        ),
        out,
    );
}
