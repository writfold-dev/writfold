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
//!
//! The engine keeps no conversation; the model's adapter does. So a resume
//! also gives the adapter what the journal says passed between the two
//! ([`Model::recall`]), and the next request carries the conversation the
//! operator sees.
use crate::{
    engine::Engine,
    event::{Command, Event, Released, Wanted},
    id::{AgentId, CallId},
    port::{Model, ModelStep, Past},
    turn::Phase,
};
use std::collections::BTreeMap;

/// A model that keeps nothing: for a replay that only wants the engine.
struct NoModel;

impl Model for NoModel {
    fn next(&mut self, _agent: AgentId, _released: &[Released]) -> Vec<ModelStep> {
        Vec::new()
    }
}

/// The engine after `events`, and every command they produced.
pub fn replay(events: impl IntoIterator<Item = Event>) -> (Engine, Vec<Command>) {
    let (engine, commands) = Engine::new();
    replay_in(engine, commands, events, &mut NoModel)
}

/// [`replay`] into an engine the host configured (standings, digest) the
/// way the live session was, so the same events reach the same commands,
/// and into `model`, which takes its conversations back. `commands` are what
/// building the engine already produced.
pub fn replay_in(
    mut engine: Engine,
    mut commands: Vec<Command>,
    events: impl IntoIterator<Item = Event>,
    model: &mut dyn Model,
) -> (Engine, Vec<Command>) {
    let mut memory = Memory::default();
    engine.replaying = true;
    for event in events {
        memory.heard(&event, model);
        let made = engine.step(event);
        for command in &made {
            memory.told(command, model);
        }
        commands.extend(made);
    }
    engine.replaying = false;
    memory.end(model);
    (engine, commands)
}

/// The text of each agent's response until its end is known: a response
/// that failed is not part of the conversation, as it was not live.
#[derive(Default)]
struct Memory {
    said: BTreeMap<AgentId, String>,
    items: BTreeMap<AgentId, (Vec<String>, String)>,
}

impl Memory {
    /// What the model said, by the events its response became.
    fn heard(&mut self, event: &Event, model: &mut dyn Model) {
        match event {
            Event::ModelText { agent, text } => {
                self.said.entry(*agent).or_default().push_str(text);
            }
            Event::ModelCall {
                agent,
                tool,
                kind,
                subject,
                args,
            } => {
                let call = Wanted::plain(tool.clone(), *kind, subject.clone(), args.clone());
                self.close(*agent, &[call], model);
            }
            Event::ModelCalls { agent, calls } => self.close(*agent, calls, model),
            Event::ModelDone { agent } => self.close(*agent, &[], model),
            Event::ModelFailed { agent, .. } => {
                self.said.remove(agent);
                self.items.remove(agent);
            }
            Event::ModelItems { agent, items, mark } => {
                self.items.insert(*agent, (items.clone(), mark.clone()));
            }
            Event::ItemsDropped { agent, why } => {
                if !why.starts_with(crate::tool::picture::TAKEN_OUT_SOURCE)
                    && !why.starts_with(crate::tool::withhold::WITHHELD_SOURCE)
                {
                    model.recall(*agent, Past::Dropped);
                }
            }
            Event::Tick { .. }
            | Event::TickBeside { .. }
            | Event::Prompt { .. }
            | Event::Attach(..)
            | Event::Verdict { .. }
            | Event::ModelUsage { .. }
            | Event::ToolOutput { .. }
            | Event::ToolReturned { .. }
            | Event::Interrupt { .. }
            | Event::OperatorMail { .. }
            | Event::TakeBack
            | Event::SessionStart
            | Event::Profiles(..)
            | Event::Children(..)
            | Event::Instructions(..)
            | Event::Configure(..)
            | Event::SessionEnd { .. }
            | Event::Compact { .. }
            | Event::Weighed { .. }
            | Event::Digested { .. }
            | Event::Rewind { .. }
            | Event::Rewound { .. }
            | Event::Cut { .. }
            | Event::Sealed { .. }
            | Event::OperatorAnswer { .. }
            | Event::OperatorChose { .. }
            | Event::WayOut { .. }
            | Event::Settled { .. }
            | Event::Loaded { .. }
            | Event::Mode(..)
            | Event::AllowOpen { .. }
            | Event::Revoke { .. }
            | Event::ListApprovals
            | Event::ShowModes
            | Event::Work(_)
            | Event::Uncertain(_)
            | Event::AuthChanged { .. }
            | Event::Model(..)
            | Event::Counted { .. }
            | Event::Starting { .. }
            | Event::OwedRenewed { .. }
            | Event::Goal { .. }
            | Event::Task(_)
            | Event::Resumed => {}
        }
    }

    fn close(&mut self, agent: AgentId, calls: &[Wanted], model: &mut dyn Model) {
        let text = self.said.remove(&agent).unwrap_or_default();
        let held = self.items.remove(&agent);
        let items = (held.as_ref()).map(|(items, mark)| (items.as_slice(), mark.as_str()));
        let said = Past::Said {
            text: &text,
            calls,
            items,
        };
        model.recall(agent, said);
    }

    /// What the engine told the model's adapter. The adapter's own answer
    /// to a rewind or a cut is in the journal; it is the same one again.
    fn told(&mut self, command: &Command, model: &mut dyn Model) {
        match command {
            Command::Request { agent, released } => {
                model.recall(*agent, Past::Released(released));
            }
            Command::Rewind { agent, passed, .. } => {
                model.rewind(*agent, *passed);
            }
            Command::Cut {
                agent,
                keep,
                owed,
                summary,
                inside,
            } => {
                model.cut(*agent, *keep, *owed, summary.as_deref(), *inside);
            }
            Command::Weigh { agent, released } => {
                if !released.is_empty() {
                    model.recall(*agent, Past::Released(released));
                }
                model.weigh(*agent);
            }
            Command::Use { agent, choice } => model.choose(*agent, choice),
            Command::Grants { agent, acts } => model.grants(*agent, acts),
            Command::Consult { .. }
            | Command::Digest { .. }
            | Command::Settle { .. }
            | Command::Ask { .. }
            | Command::Tree { .. }
            | Command::HeldIn
            | Command::Work(..)
            | Command::Seal { .. }
            | Command::Dispatch { .. }
            | Command::Cancel { .. }
            | Command::Show(..)
            | Command::Release(..)
            | Command::Loaded { .. }
            | Command::Count { .. }
            | Command::StopTask { .. }
            | Command::MailFate { .. } => {}
        }
    }

    /// The journal stopped inside a response: its text was shown, so it is
    /// kept.
    fn end(&mut self, model: &mut dyn Model) {
        // Items without the calls they asked for cannot be sent back.
        self.items.clear();
        for agent in self.said.keys().copied().collect::<Vec<_>>() {
            self.close(agent, &[], model);
        }
    }
}

/// Calls with a journaled intent and no journaled return that no earlier
/// resume reconciled (`settled`, #1539), in intent order.
pub fn uncertain(intents: &[CallId], events: &[Event], settled: &[CallId]) -> Vec<CallId> {
    intents
        .iter()
        .copied()
        .filter(|call| !settled.contains(call))
        .filter(|call| {
            !events.iter().any(
                |event| matches!(event, Event::ToolReturned { call: done, .. } if done == call),
            )
        })
        .collect()
}

/// The events that close what the journal left open: the resume (no
/// request to the operator is shown again, no session approval by words is
/// in force), when either is held, the messages that waited given back to the
/// operator, then one interrupt per agent whose turn is not idle.
pub fn close(engine: &Engine) -> Vec<Event> {
    let mut events = Vec::new();
    if !engine.waiting().is_empty() || !engine.approvals().is_empty() {
        events.push(Event::Resumed);
    }
    // Before the turns end: a cut may be open with no turn (#872).
    if engine.has_unsent() {
        events.push(Event::TakeBack);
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
