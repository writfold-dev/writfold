//! The journal against `spec/HarnessJournal.tla`: replay reproduces the
//! commands, no call runs before its intent, an uncertain call is never
//! dispatched again, and resume closes a turn left in progress.
use super::*;
use crate::{
    drive::{Driver, Ports},
    event::View,
    mock::{MemoryJournal, demo},
    tool::Status,
};

/// The demo, journaled: what it showed and how many calls it dispatched.
fn journaled(journal: &mut MemoryJournal, fuel: usize) -> (Engine, Vec<View>) {
    let (mut engine, _) = Engine::new();
    let (mut model, mut policy, tools) = (demo::model(), demo::policy(), demo::tools());
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: crate::id::AgentId::MAIN,
        text: demo::PROMPT.to_owned(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(journal),
    };
    let shown = driver.settle(&mut engine, &mut ports, fuel);
    (engine, shown)
}

fn views(commands: &[Command]) -> Vec<&View> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Show(view) => Some(view),
            _ => None,
        })
        .collect()
}

fn dispatched(commands: &[Command]) -> Vec<CallId> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Dispatch { permit } => Some(permit.call().id),
            _ => None,
        })
        .collect()
}

#[test]
fn replaying_the_journal_reproduces_the_commands() {
    let mut journal = MemoryJournal::default();
    let (engine, shown) = journaled(&mut journal, 10_000);
    let (again, commands) = replay(journal.events.clone());
    // Everything the run showed, in order, after the session's opening views.
    let replayed = views(&commands);
    assert!(replayed.ends_with(&shown.iter().collect::<Vec<_>>()));
    // Every dispatch the replay produces had its intent journaled.
    assert_eq!(dispatched(&commands), journal.intents);
    assert!(!journal.intents.is_empty());
    assert_eq!(again.applied(), engine.applied());
    assert!(uncertain(&journal.intents, &journal.events).is_empty());
}

#[test]
fn no_call_runs_before_its_intent_is_durable() {
    // The journal fails after the prompt: nothing may run after that.
    let mut journal = MemoryJournal {
        fail_after: Some(1),
        ..MemoryJournal::default()
    };
    let (_, shown) = journaled(&mut journal, 10_000);
    assert!(journal.intents.is_empty());
    // A spawn runs inside the engine, not at the edge: it is replayed, not
    // carried out, so it needs no intent. Every call the edge would run failed.
    let spawns: Vec<CallId> = shown
        .iter()
        .filter_map(|view| match view {
            View::CallStarted { call, tool, .. } if tool == "spawn" => Some(*call),
            _ => None,
        })
        .collect();
    let finished: Vec<(CallId, Status)> = shown
        .iter()
        .filter_map(|view| match view {
            View::CallFinished { call, status, .. } if !spawns.contains(call) => {
                Some((*call, *status))
            }
            _ => None,
        })
        .collect();
    assert!(finished.len() >= 3);
    assert!(finished.iter().all(|(_, status)| *status == Status::Error));
    assert!(shown.iter().any(
        |view| matches!(view, View::Notice { text, .. } if text.contains("journal is incomplete"))
    ));
}

#[test]
fn a_crash_after_intent_leaves_the_call_uncertain_and_resume_never_runs_it() {
    let mut journal = MemoryJournal::default();
    journaled(&mut journal, 10_000);
    let first = journal.intents.first().copied();
    let first = first.unwrap_or(CallId(u64::MAX));
    // The crash: the journal ends at the first intent, before its return.
    let cut = journal
        .events
        .iter()
        .position(|event| matches!(event, Event::ToolReturned { call, .. } if *call == first))
        .unwrap_or(journal.events.len());
    let events: Vec<Event> = journal.events[..cut].to_vec();
    assert_eq!(uncertain(&journal.intents[..1], &events), [first]);
    let (mut engine, commands) = replay(events);
    // Replay produced the dispatch the crashed run made; resume runs nothing.
    assert_eq!(dispatched(&commands).last(), Some(&first));
    let closing = close(&engine);
    assert_eq!(closing.len(), 1);
    let mut after = Vec::new();
    for event in closing {
        after.extend(engine.step(event));
    }
    assert!(dispatched(&after).is_empty());
    assert!(after.iter().any(|command| matches!(
        command,
        Command::Show(View::CallFinished { trailer, .. }) if trailer.contains("uncertain")
    )));
    assert!(close(&engine).is_empty());
}
