//! A context cut through the engine, the driver and Core's policy (#466):
//! the rows the session start injected are put back after the cut.
use super::*;
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Cut, Event, Released, Weight},
    mock::{MemoryJournal, MockTools, ScriptedModel},
    port::{Model, ModelStep},
};

/// A scripted model that can be cut, and remembers what it was told.
#[derive(Default)]
struct Cuttable(ScriptedModel);

impl Model for Cuttable {
    fn next(&mut self, agent: AgentId, released: &[Released]) -> Vec<ModelStep> {
        self.0.next(agent, released)
    }

    fn weigh(&mut self, _: AgentId) -> Option<Weight> {
        Some(Weight {
            dropped: 1,
            keep: 8,
            ..Weight::default()
        })
    }

    fn cut(&mut self, _: AgentId, keep: usize, _: usize, _: Option<&str>, _: bool) -> Cut {
        Cut::Done {
            dropped: 1,
            kept: keep,
            prompts: 0,
        }
    }
}

fn notes(model: &Cuttable) -> Vec<String> {
    (model.0.seen.iter())
        .filter_map(|(_, row)| match row {
            Released::Note { source, .. } => Some(source.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_start_packet_is_put_back_after_a_real_cut_and_not_before() -> TestResult {
    let (_dir, at) = kb("cuts")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let (mut engine, _) = Engine::new();
    let mut driver = Driver::default();
    let mut model = Cuttable::default();
    model.0.script(
        AgentId::MAIN,
        vec![vec![ModelStep::Text("one".into()), ModelStep::Done]],
    );
    let (tools, mut journal) = (MockTools { tools: vec![] }, MemoryJournal::default());
    let mut step = |driver: &mut Driver, model: &mut Cuttable| {
        let mut ports = Ports {
            model,
            policy: &mut policy,
            tools: &tools,
            journal: Some(&mut journal),
        };
        driver.settle(&mut engine, &mut ports, 400)
    };
    driver.push(Event::SessionStart);
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "first".into(),
        blocks: Vec::new(),
    });
    step(&mut driver, &mut model);
    assert_eq!(notes(&model), ["session-start"], "the packet came once");
    driver.push(Event::Compact { asked: None });
    step(&mut driver, &mut model);
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "second".into(),
        blocks: Vec::new(),
    });
    step(&mut driver, &mut model);
    assert_eq!(
        notes(&model),
        ["session-start", "session-start"],
        "the cut put the required row back, once"
    );
    Ok(())
}
