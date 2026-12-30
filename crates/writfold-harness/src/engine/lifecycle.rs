//! Agent vs. turn lifecycle, resting, continue, `wait`, `stop`, and `hand_over`
//! (#1839, #1840). Every decision delegates to Core's proved `native::wait`,
//! `native::budget`, `native::mail`, `native::task`, and `native::goal`.
pub(crate) mod cont;
pub(crate) mod ops;
pub(crate) mod wake;

use super::{Engine, Tree};
use crate::{
    event::{Command, Released},
    id::{AgentId, CallId},
    tool::{Call, Coverage},
    turn::Ended,
};

/// Who owns a child's current or last turn (#1839, #1840).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TurnOwner {
    /// Foreground `spawn`: owned by the parent's `spawn` call.
    Call(AgentId, CallId),
    /// Background `spawn` or owner-continued turn: owned by the owner's turn.
    Turn(AgentId),
    /// Handed over to the session, or started by the operator writing to a resting child.
    Session,
}

/// Lifecycle state of an agent (separate from any individual turn, #1839).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AgentState {
    Working,
    Resting,
    Closed,
}

/// The four lifecycle ways a turn ends (#1839, `Lifetime.lean`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LifecycleHow {
    Settled,
    Unsettled,
    Stopped,
    Lost,
}

impl LifecycleHow {
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Settled => "settled",
            Self::Unsettled => "unsettled",
            Self::Stopped => "stopped",
            Self::Lost => "lost",
        }
    }
}

/// Result of a child's turn, carried once to its owner (`told` marks when a
/// request of the owner carrying it has left).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct TurnResult {
    pub turn_num: u32,
    pub how: LifecycleHow,
    pub reason: Option<String>,
    pub said: String,
    pub text: String,
    pub coverage: Coverage,
    pub told: bool,
    pub told_at_req: Option<u64>,
    pub told_via_call: Option<CallId>,
    pub operator_started: bool,
}

/// A parked `wait(handles, seconds)` call on an agent (#1839).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct WaitingCall {
    pub call_id: CallId,
    pub targets: Vec<AgentId>,
    pub deadline_ms: Option<u64>,
    pub woken: bool,
}

/// Lifecycle fields grouped inside [`super::Agent`] so `Agent` stays within
/// its structural ratchet.
#[derive(Debug)]
pub(crate) struct AgentLife {
    pub state: AgentState,
    pub turn_num: u32,
    pub owner: Option<TurnOwner>,
    pub budget_owner: Option<AgentId>,
    pub spawner: Option<AgentId>,
    pub last_result: Option<TurnResult>,
    pub sealing: Option<Ended>,
    pub sealed: Option<String>,
    pub lent_plan: bool,
    pub lent_write_for_turn: bool,
    pub lent_plan_for_turn: bool,
    pub asked_write: bool,
    pub asked_plan: bool,
    pub pending_adopt: Option<(AgentId, Call)>,
    pub requests_sent: u64,
    pub last_call_req: u64,
    pub waiting_call: Option<WaitingCall>,
    pub turn_deadline_ms: Option<u64>,
    pub stop_nudge_count: u8,
    /// Stated token weight of pictures released since the last reported usage (#1593).
    pub pending_picture_tokens: u64,
}

impl AgentLife {
    pub(crate) fn for_new(parent: Option<(AgentId, CallId)>) -> Self {
        let (owner, spawner, budget_owner) = match parent {
            Some((p, c)) => (Some(TurnOwner::Call(p, c)), Some(p), Some(p)),
            None => (None, None, None),
        };
        Self {
            state: AgentState::Working,
            turn_num: 1,
            owner,
            budget_owner,
            spawner,
            last_result: None,
            sealing: None,
            sealed: None,
            lent_plan: false,
            lent_write_for_turn: false,
            lent_plan_for_turn: false,
            asked_write: false,
            asked_plan: false,
            pending_adopt: None,
            requests_sent: 0,
            last_call_req: 0,
            waiting_call: None,
            turn_deadline_ms: None,
            stop_nudge_count: 0,
            pending_picture_tokens: 0,
        }
    }
}

/// If `agent` still owns live background child turns, nudge it once (up to its
/// stop-nudge limit) to wait, stop, or hand them over, and return `true` (#1839).
pub(crate) fn nudge_if_live_children(
    engine: &mut Engine,
    agent: AgentId,
    out: &mut Vec<Command>,
) -> bool {
    let live_kids = live_owned_children(engine, agent);
    if live_kids.is_empty() {
        return false;
    }
    let limit = engine.goal_stop_limit(agent);
    let nudges = engine
        .agents
        .get(&agent)
        .map_or(u8::MAX, |s| s.life.stop_nudge_count);
    if nudges >= limit {
        return false;
    }
    let names: Vec<String> = live_kids
        .iter()
        .filter_map(|id| engine.agents.get(id).map(|s| s.address.clone()))
        .collect();
    let note = format!(
        "cannot end turn while you still own live children: {} — wait for them, stop them, or hand them over",
        names.join(", ")
    );
    if let Some(state) = engine.agents.get_mut(&agent) {
        state.life.stop_nudge_count = state.life.stop_nudge_count.saturating_add(1);
        state.released.push(Released::Note {
            source: "stop".to_owned(),
            text: note.clone(),
        });
    }
    out.push(Command::Show(crate::event::View::Notice {
        agent,
        text: note,
    }));
    engine.request(agent, out);
    true
}

/// Live child turns currently owned by `owner`'s turn (excluding handed-over
/// session-owned turns and resting/closed agents).
pub(crate) fn live_owned_children(engine: &Engine, owner: AgentId) -> Vec<AgentId> {
    engine
        .agents
        .iter()
        .filter(|(_, s)| {
            s.life.state == AgentState::Working
                && matches!(s.life.owner, Some(TurnOwner::Turn(p)) if p == owner)
        })
        .map(|(id, _)| *id)
        .collect()
}

/// All live child turns owned by `owner` (either by its turn or by a call).
pub(crate) fn all_live_owned(engine: &Engine, owner: AgentId) -> Vec<AgentId> {
    engine
        .agents
        .iter()
        .filter(|(_, s)| {
            s.life.state == AgentState::Working
                && matches!(
                    s.life.owner,
                    Some(TurnOwner::Turn(p) | TurnOwner::Call(p, _)) if p == owner
                )
        })
        .map(|(id, _)| *id)
        .collect()
}

/// Unclosed (`Working` or `Resting`) children spawned by `spawner`.
pub(crate) fn unclosed_children_of(engine: &Engine, spawner: AgentId) -> Vec<AgentId> {
    engine
        .agents
        .iter()
        .filter(|(_, s)| s.life.spawner == Some(spawner) && s.life.state != AgentState::Closed)
        .map(|(id, _)| *id)
        .collect()
}

/// Total working children across the session.
pub(crate) fn working_children_in_session(engine: &Engine) -> usize {
    engine
        .agents
        .iter()
        .filter(|(id, s)| **id != AgentId::MAIN && s.life.state == AgentState::Working)
        .count()
}

/// Whether the session currently owns any live handed-over child turn (#1840).
pub fn has_handed_over_turn(engine: &Engine) -> bool {
    engine.agents.iter().any(|(id, s)| {
        *id != AgentId::MAIN
            && s.life.state == AgentState::Working
            && s.life.owner == Some(TurnOwner::Session)
    })
}

/// Whether `agent` is currently resting between turns (#1839).
pub fn is_resting(engine: &Engine, agent: AgentId) -> bool {
    engine
        .agents
        .get(&agent)
        .is_some_and(|s| s.life.state == AgentState::Resting)
}

/// Addresses of live session-owned handed-over child turns (for presence/footer).
pub(crate) fn handed_over_addresses(engine: &Engine) -> Vec<String> {
    engine
        .agents
        .iter()
        .filter(|(id, s)| {
            **id != AgentId::MAIN
                && s.life.state == AgentState::Working
                && s.life.owner == Some(TurnOwner::Session)
        })
        .map(|(_, s)| s.address.clone())
        .collect()
}

/// Format a child turn result as a notice for its owner.
pub(crate) fn format_result_notice(addr: &str, r: &TurnResult) -> String {
    let reason = r
        .reason
        .as_deref()
        .map(|why| format!(" ({why})"))
        .unwrap_or_default();
    if r.text.is_empty() {
        format!("ended {addr} turn {} {}{reason}", r.turn_num, r.how.word())
    } else {
        format!(
            "ended {addr} turn {} {}{reason}:\n{}",
            r.turn_num,
            r.how.word(),
            r.text
        )
    }
}

/// Called right before `Command::Request { agent, released }` leaves:
/// increments `requests_sent`, marks any child result already carried by a
/// tool result in `released` as told at this request number, and injects any
/// other untold child turn result owned by `agent` once.
pub(crate) fn deliver_untold_on_request(
    engine: &mut Engine,
    agent: AgentId,
    released: &mut Vec<Released>,
) {
    let req_num = match engine.agents.get_mut(&agent) {
        Some(state) => {
            state.life.requests_sent = state.life.requests_sent.saturating_add(1);
            state.life.requests_sent
        }
        None => return,
    };
    let carried_calls: Vec<CallId> = released
        .iter()
        .filter_map(|item| match item {
            Released::Result { call, .. } | Released::Refusal { call, .. } => Some(*call),
            _ => None,
        })
        .collect();
    let targets: Vec<(AgentId, String, bool)> = engine
        .agents
        .iter()
        .filter_map(|(&id, s)| {
            let r = s.life.last_result.as_ref()?;
            if r.told {
                return None;
            }
            let owned = match s.life.owner {
                Some(TurnOwner::Turn(p) | TurnOwner::Call(p, _)) => p == agent,
                Some(TurnOwner::Session) => agent == AgentId::MAIN,
                None => false,
            };
            if !owned {
                return None;
            }
            let already_in_call = r.told_via_call.is_some_and(|c| carried_calls.contains(&c));
            Some((id, s.address.clone(), already_in_call))
        })
        .collect();
    for (child, addr, already_in_call) in targets {
        if let Some(state) = engine.agents.get_mut(&child)
            && let Some(r) = state.life.last_result.as_mut()
        {
            r.told = true;
            r.told_at_req = Some(req_num);
            if !already_in_call {
                released.push(Released::Note {
                    source: "agent".to_owned(),
                    text: format_result_notice(&addr, r),
                });
            }
        }
    }
}

/// Close an agent for good: closes its mailbox, seals an unsealed own tree,
/// and cascades close to any resting/working children it spawned.
pub(crate) fn close_agent(engine: &mut Engine, agent: AgentId, out: &mut Vec<Command>) {
    if agent == AgentId::MAIN {
        return;
    }
    // Cascade close to unclosed children spawned by this agent.
    let kids = unclosed_children_of(engine, agent);
    for kid in kids {
        if engine
            .agents
            .get(&kid)
            .is_some_and(|s| s.life.state == AgentState::Working)
        {
            engine.interrupt(kid, out);
        }
        close_agent(engine, kid, out);
    }
    let already_closed = engine
        .agents
        .get(&agent)
        .is_none_or(|s| s.life.state == AgentState::Closed);
    if already_closed {
        return;
    }
    if let Some(state) = engine.agents.get_mut(&agent) {
        state.life.state = AgentState::Closed;
        state.finished = true;
    }
    engine.close_box(agent, out);
    let needs_seal = engine
        .agents
        .get(&agent)
        .is_some_and(|s| matches!(s.tree, Tree::Own(_)) && s.life.sealed.is_none());
    if needs_seal {
        out.push(Command::Seal { agent });
    }
}

/// Close every remaining live or resting child at session end (#1840).
pub(crate) fn close_all_on_session_end(engine: &mut Engine, out: &mut Vec<Command>) {
    let working: Vec<AgentId> = engine
        .agents
        .iter()
        .filter(|(id, s)| **id != AgentId::MAIN && s.life.state == AgentState::Working)
        .map(|(id, _)| *id)
        .collect();
    for child in working {
        engine.interrupt(child, out);
    }
    let resting: Vec<AgentId> = engine
        .agents
        .iter()
        .filter(|(id, s)| **id != AgentId::MAIN && s.life.state == AgentState::Resting)
        .map(|(id, _)| *id)
        .collect();
    for child in resting {
        close_agent(engine, child, out);
    }
}

/// Mark any child that was still `Working` when the process died as `Lost`
/// on resume (#1839).
pub(crate) fn mark_working_lost_on_resume(engine: &mut Engine) {
    for (&id, state) in &mut engine.agents {
        if id != AgentId::MAIN && state.life.state == AgentState::Working {
            state.life.state = AgentState::Closed;
            state.finished = true;
            state.life.last_result = Some(TurnResult {
                turn_num: state.life.turn_num,
                how: LifecycleHow::Lost,
                reason: Some("session process ended".to_owned()),
                said: state.last_text.clone(),
                text: state.last_text.clone(),
                coverage: Coverage::Unknown,
                told: false,
                told_at_req: None,
                told_via_call: None,
                operator_started: false,
            });
        }
    }
}
