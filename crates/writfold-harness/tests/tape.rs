//! The golden tape (#527), through the public driver: no test host stands
//! in for the real one, so the driver itself journals and counts.
use writfold_harness::{
    drive::{Driver, Ports},
    engine::{Engine, report::fold},
    event::{Command, Event},
    id::AgentId,
    mock::{MemoryJournal, demo},
};

/// The golden tape: a session with a child, journaled by the driver.
/// The child's manifest is the fold of the journal's released lines,
/// the `counted` event holds that same fold, and replaying the events
/// releases the same calls again.
#[test]
fn a_childs_manifest_is_the_fold_of_the_journals_released_lines() {
    let (mut engine, _) = Engine::new();
    let (mut model, mut policy, tools) = (demo::model(), demo::policy(), demo::tools());
    let mut journal = MemoryJournal::default();
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".to_owned(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    driver.settle(&mut engine, &mut ports, 10_000);
    // The reviewer, the last spawned: it makes several calls.
    let child = AgentId(3);
    let tally = fold(&journal.releases, child);
    assert!(tally.calls >= 2, "{tally:?}");
    let counted: Vec<_> = (journal.events.iter())
        .filter_map(|event| match event {
            Event::Counted { agent, tally } if *agent == child => Some(*tally),
            _ => None,
        })
        .collect();
    assert_eq!(counted, [tally], "the journal holds the count it made");
    // Every released line names its call, once.
    let mut calls: Vec<_> = journal.releases.iter().map(|r| r.call).collect();
    calls.sort();
    calls.dedup();
    assert_eq!(calls.len(), journal.releases.len());
    // Replay releases the same calls with the same hows.
    let (_, commands) = writfold_harness::replay::replay(journal.events.clone());
    let replayed: Vec<_> = (commands.into_iter())
        .filter_map(|command| match command {
            Command::Release(release) => Some(release),
            _ => None,
        })
        .collect();
    assert_eq!(replayed, journal.releases);
}
