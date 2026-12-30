//! Child turn result recording and unified wake counter across marked tasks,
//! handed-over turns, and outside program messages (#1839, #1840).
use super::{
    AgentState, LifecycleHow, TurnOwner, TurnResult, format_result_notice, ops::recheck_wait,
};
use crate::{
    engine::Engine,
    event::{Command, Released, TaskView, View},
    id::AgentId,
    tool::Coverage,
    turn::{Ended, Input, Phase},
};
use writfold_core::native::task::{self, WakeSource};

/// Lifecycle classification from turn-kernel `Ended` + spent/broke flags.
pub(crate) fn classify_end(
    how: Ended,
    spent: bool,
    broke: bool,
    asks: bool,
) -> (LifecycleHow, Option<String>) {
    match how {
        Ended::Settled if asks => (LifecycleHow::Unsettled, Some("asks".to_owned())),
        Ended::Settled => (LifecycleHow::Settled, None),
        Ended::Unsettled => (LifecycleHow::Unsettled, Some("not settled".to_owned())),
        Ended::Interrupted if spent => {
            (LifecycleHow::Unsettled, Some("out of requests".to_owned()))
        }
        Ended::Interrupted if broke => (
            LifecycleHow::Unsettled,
            Some("the provider refused".to_owned()),
        ),
        Ended::Interrupted | Ended::Declined | Ended::Held => (LifecycleHow::Stopped, None),
    }
}

/// Record a child's finished turn result and notify any parked `wait` or
/// session wake (#1839, #1840).
#[expect(clippy::too_many_arguments, reason = "internal child result hand-off")]
pub(crate) fn record_child_result(
    engine: &mut Engine,
    child: AgentId,
    how: Ended,
    spent: bool,
    broke: bool,
    said: String,
    text: String,
    coverage: Coverage,
    out: &mut Vec<Command>,
) {
    let asks = how == Ended::Settled && said.trim_end().ends_with('?');
    let (life_how, reason) = classify_end(how, spent, broke, asks);
    let Some((owner, spawner, addr, op_started, turn_num)) = engine.agents.get(&child).map(|s| {
        (
            s.life.owner,
            s.life.spawner,
            s.address.clone(),
            s.life
                .last_result
                .as_ref()
                .is_some_and(|r| r.operator_started),
            s.life.turn_num,
        )
    }) else {
        return;
    };
    let result = TurnResult {
        turn_num,
        how: life_how,
        reason,
        said: said.clone(),
        text: text.clone(),
        coverage,
        told: false,
        told_at_req: None,
        told_via_call: None,
        operator_started: op_started,
    };
    let notice = format_result_notice(&addr, &result);
    if let Some(s) = engine.agents.get_mut(&child) {
        s.life.last_result = Some(result);
    }
    match owner {
        Some(TurnOwner::Call(parent, call)) => {
            if let Some(s) = engine.agents.get_mut(&child)
                && let Some(r) = s.life.last_result.as_mut()
            {
                r.told_via_call = Some(call);
            }
            let stopped = !spent && !broke;
            engine.child_returned(
                (parent, call),
                (child, how, stopped),
                (text, coverage),
                said,
                out,
            );
        }
        Some(TurnOwner::Turn(parent)) => recheck_wait(engine, parent, out),
        Some(TurnOwner::Session) => {
            deliver_session_result(engine, child, spawner, op_started, notice, out);
        }
        None => {}
    }
}

fn deliver_session_result(
    engine: &mut Engine,
    child: AgentId,
    spawner: Option<AgentId>,
    op_started: bool,
    notice: String,
    out: &mut Vec<Command>,
) {
    if !op_started {
        if !engine.tasks.session_live {
            out.push(Command::Show(View::Notice {
                agent: AgentId::MAIN,
                text: notice,
            }));
            if let Some(s) = engine.agents.get_mut(&child)
                && let Some(r) = s.life.last_result.as_mut()
            {
                r.told = true;
            }
            return;
        }
        try_wake_handed_over(engine, out);
        return;
    }
    out.push(Command::Show(View::Notice {
        agent: AgentId::MAIN,
        text: notice.clone(),
    }));
    if let Some(spawner_id) = spawner
        && let Some(sp) = engine.agents.get_mut(&spawner_id)
    {
        sp.released.push(Released::Note {
            source: "agent".to_owned(),
            text: notice,
        });
    }
    if let Some(s) = engine.agents.get_mut(&child)
        && let Some(r) = s.life.last_result.as_mut()
    {
        r.told = true;
    }
}

fn wake_limit(engine: &Engine) -> u32 {
    if engine.tasks.config.wakes > 0 {
        engine.tasks.config.wakes
    } else {
        task::WAKE_BOUND
    }
}

fn main_is_idle(engine: &Engine) -> bool {
    engine.phase(AgentId::MAIN) == Some(Phase::Idle) && engine.free() && engine.waiting.is_empty()
}

fn finish_wake(engine: &mut Engine, note: String, limit: u32, out: &mut Vec<Command>) {
    let under_goal = engine.goal_granted().is_some();
    let next_wakes = if under_goal {
        engine.tasks.wakes
    } else {
        task::step_wake(engine.tasks.wakes, false, true)
    };
    engine.tasks.wakes = next_wakes;
    engine.tasks.attended_turn = false;
    out.push(Command::Show(View::Task(TaskView::Woken {
        note,
        wake_num: (!under_goal).then_some(next_wakes),
        wake_limit: limit,
    })));
    crate::engine::allowance::renew_wake(engine);
    let wait = engine.fresh();
    engine.advance(AgentId::MAIN, Input::Prompt(wait), out);
}

/// Attempt to wake an idle `MAIN` under the unified wake counter of 3 (#1840)
/// when a handed-over child turn ends.
pub(crate) fn try_wake_handed_over(engine: &mut Engine, out: &mut Vec<Command>) {
    if !engine.tasks.session_live || !main_is_idle(engine) || engine.tasks.typing {
        return;
    }
    let untold_handed: Vec<(AgentId, String)> = engine
        .agents
        .iter()
        .filter_map(|(&id, s)| {
            if id == AgentId::MAIN
                || s.life.owner != Some(TurnOwner::Session)
                || s.life.state == AgentState::Working
            {
                return None;
            }
            let r = s.life.last_result.as_ref()?;
            if r.told || r.operator_started {
                return None;
            }
            Some((id, format_result_notice(&s.address, r)))
        })
        .collect();
    if untold_handed.is_empty() {
        return;
    }
    let limit = wake_limit(engine);
    let can = task::can_wake_any(
        WakeSource::HandedOver,
        true,
        true,
        engine.tasks.last,
        engine.tasks.wakes,
        limit,
    );
    if !engine.goal_wake(can) {
        if engine.tasks.wakes >= limit {
            out.push(Command::Show(View::Task(TaskView::Held {
                wakes: engine.tasks.wakes,
                limit,
            })));
            out.push(Command::Show(View::Notice {
                agent: AgentId::MAIN,
                text: format!(
                    "wake bound of {limit} reached; handed-over result waits for your next prompt"
                ),
            }));
        }
        return;
    }
    let combined = untold_handed
        .iter()
        .map(|(_, note)| note.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    finish_wake(engine, combined, limit, out);
}

/// Attempt to wake an idle `MAIN` from an outside program message under the
/// SAME unified wake counter of 3 (#1840).
pub(crate) fn try_wake_outside_mail(
    engine: &mut Engine,
    text: String,
    enabled: bool,
    out: &mut Vec<Command>,
) -> bool {
    if !engine.tasks.session_live {
        return false;
    }
    let idle = main_is_idle(engine);
    let limit = wake_limit(engine);
    let can = task::can_wake_any(
        WakeSource::OutsideMail,
        enabled,
        idle,
        engine.tasks.last,
        engine.tasks.wakes,
        limit,
    );
    if !engine.goal_wake(can) {
        if enabled && idle && engine.tasks.wakes >= limit {
            out.push(Command::Show(View::Task(TaskView::Held {
                wakes: engine.tasks.wakes,
                limit,
            })));
            out.push(Command::Show(View::Notice {
                agent: AgentId::MAIN,
                text: format!(
                    "wake bound of {limit} reached; outside message waits for your next prompt"
                ),
            }));
        }
        return false;
    }
    if let Some(state) = engine.agents.get_mut(&AgentId::MAIN) {
        state.released.push(Released::Mail {
            from: crate::bus::Sender::Program,
            from_address: "program".to_owned(),
            text: text.clone(),
        });
    }
    finish_wake(engine, text, limit, out);
    true
}
