//! A rewind through the driver (#454): the adapter is told how many prompts
//! to keep, the engine forgets the rest, and a replay of the journal holds.
use super::{Driver, Ports};
use crate::{
    engine::Engine,
    event::{Event, View},
    id::AgentId,
    mock::{MemoryJournal, MockPolicy, ScriptedModel, demo},
};

fn ask(driver: &mut Driver, text: &str) {
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: text.to_owned(),
        blocks: Vec::new(),
    });
}

fn settle(
    driver: &mut Driver,
    engine: &mut Engine,
    model: &mut ScriptedModel,
    journal: &mut MemoryJournal,
) -> Vec<View> {
    let (mut policy, tools) = (MockPolicy::default(), demo::tools());
    let mut ports = Ports {
        model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(journal),
    };
    driver.settle(engine, &mut ports, 1_000)
}

#[test]
fn a_rewind_drops_the_prompt_and_all_after_it_and_a_replay_holds() {
    let (mut engine, _) = Engine::new();
    let (mut model, mut journal) = (ScriptedModel::default(), MemoryJournal::default());
    let mut driver = Driver::default();
    for text in ["one", "two", "three"] {
        ask(&mut driver, text);
        settle(&mut driver, &mut engine, &mut model, &mut journal);
    }
    driver.push(Event::Rewind {
        agent: AgentId::MAIN,
        keep: 1,
    });
    let views = settle(&mut driver, &mut engine, &mut model, &mut journal);
    assert_eq!(model.rewound, [(AgentId::MAIN, 1)]);
    assert!(
        views.contains(&View::Rewound {
            agent: AgentId::MAIN,
            keep: 1
        }),
        "{views:?}"
    );

    // Prompt 1 is gone: asking for it, or a later one, rewinds nothing.
    driver.push(Event::Rewind {
        agent: AgentId::MAIN,
        keep: 1,
    });
    let again = settle(&mut driver, &mut engine, &mut model, &mut journal);
    assert_eq!(model.rewound.len(), 1);
    assert!(format!("{again:?}").contains("no such prompt"), "{again:?}");

    // The edited prompt goes in its place, and a replay of the journal
    // reaches the same state.
    ask(&mut driver, "two, edited");
    settle(&mut driver, &mut engine, &mut model, &mut journal);
    let (replayed, _) = crate::replay::replay(journal.events.clone());
    assert_eq!(replayed.applied(), engine.applied());
    driver.push(Event::Rewind {
        agent: AgentId::MAIN,
        keep: 0,
    });
    settle(&mut driver, &mut engine, &mut model, &mut journal);
    assert_eq!(
        model.rewound.last(),
        Some(&(AgentId::MAIN, 0)),
        "{:?}",
        model.rewound
    );
}

#[test]
fn a_model_that_cannot_go_back_leaves_every_prompt_where_it_was() {
    struct Stuck(ScriptedModel);
    impl crate::port::Model for Stuck {
        fn next(
            &mut self,
            agent: AgentId,
            released: &[crate::event::Released],
        ) -> Vec<crate::port::ModelStep> {
            self.0.next(agent, released)
        }
    }
    let (mut engine, _) = Engine::new();
    let (mut model, mut journal) = (Stuck(ScriptedModel::default()), MemoryJournal::default());
    let (mut policy, tools) = (MockPolicy::default(), demo::tools());
    let mut driver = Driver::default();
    ask(&mut driver, "one");
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    driver.settle(&mut engine, &mut ports, 1_000);
    driver.push(Event::Rewind {
        agent: AgentId::MAIN,
        keep: 0,
    });
    let views = driver.settle(&mut engine, &mut ports, 1_000);
    assert!(format!("{views:?}").contains("cannot go back"), "{views:?}");
    assert!(!views.iter().any(|v| matches!(v, View::Rewound { .. })));
}
