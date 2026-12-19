//! Replay and resume (#470). A journal is the list of events the engine
//! applied; giving them to a fresh engine reproduces the same commands,
//! because the engine reads nothing else. Replay carries none of them
//! out: it runs no tool, asks no site and sends no request.
//!
//! Resume decides nothing new. A call whose intent is journaled and whose
//! return is not is *uncertain* (`spec/HarnessJournal.tla`): it may or may
//! not have taken effect. Resume never dispatches it again. A turn still
//! in progress at the end of the journal is closed by the engine's own
//! interrupt, which ends the turn (`interrupt_ends`, #464) and shows a
//! running call as uncertain; to try it again the model or the operator
//! asks again, and that is a new call.
use crate::{
    engine::Engine,
    event::{Command, Event},
    id::CallId,
    turn::Phase,
};

/// The engine after `events`, and every command they produced.
pub fn replay(events: impl IntoIterator<Item = Event>) -> (Engine, Vec<Command>) {
    let (engine, commands) = Engine::new();
    replay_in(engine, commands, events)
}

/// [`replay`] into an engine the host configured (standings, digest) the
/// way the live session was, so the same events reach the same commands.
/// `commands` are what building it already produced.
pub fn replay_in(
    mut engine: Engine,
    mut commands: Vec<Command>,
    events: impl IntoIterator<Item = Event>,
) -> (Engine, Vec<Command>) {
    for event in events {
        commands.extend(engine.step(event));
    }
    (engine, commands)
}

/// Calls with a journaled intent and no journaled return, in intent order.
pub fn uncertain(intents: &[CallId], events: &[Event]) -> Vec<CallId> {
    intents
        .iter()
        .copied()
        .filter(|call| {
            !events.iter().any(
                |event| matches!(event, Event::ToolReturned { call: done, .. } if done == call),
            )
        })
        .collect()
}

/// The events that close what the journal left open: the resume (no
/// request to the operator is shown again, no session approval is in
/// force), when either is held, then one interrupt per agent whose turn is not idle.
pub fn close(engine: &Engine) -> Vec<Event> {
    let mut events = Vec::new();
    if !engine.waiting().is_empty() || !engine.approvals().is_empty() {
        events.push(Event::Resumed);
    }
    events.extend(
        engine
            .agents()
            .into_iter()
            .filter(|agent| !matches!(engine.phase(*agent), None | Some(Phase::Idle)))
            .map(|agent| Event::Interrupt { agent }),
    );
    events
}

#[cfg(test)]
mod tests;
