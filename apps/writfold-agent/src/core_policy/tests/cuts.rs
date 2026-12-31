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

fn kb_cmd(args: &[&str], at: &std::path::Path) {
    let mut owned: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    owned.push("--kb".into());
    owned.push(at.display().to_string());
    let out = writfold_app::kb::main(&owned, at.to_path_buf());
    assert_eq!(out.code, 0, "{}{}", out.stdout, out.stderr);
}

#[test]
fn a_cut_rebuilds_the_start_packet_so_the_next_request_names_the_newest_checkpoint() -> TestResult {
    let (_dir, at) = kb("cuts-fresh")?;
    kb_cmd(
        &[
            "checkpoint",
            "--new-run",
            "--project",
            "demo",
            "--task",
            "Cut refresh test",
            "--note",
            "checkpoint-1-initial",
        ],
        &at,
    );
    let mut policy = CorePolicy::open(&at, &at, "s-fresh", None)?;
    let (mut engine, _) = Engine::new();
    let mut driver = Driver::default();
    let mut model = Cuttable::default();
    model.0.script(
        AgentId::MAIN,
        vec![
            vec![ModelStep::Text("one".into()), ModelStep::Done],
            vec![ModelStep::Text("two".into()), ModelStep::Done],
        ],
    );
    let (tools, mut journal) = (MockTools { tools: vec![] }, MemoryJournal::default());
    let mut step = |driver: &mut Driver, model: &mut Cuttable, policy: &mut CorePolicy| {
        let mut ports = Ports {
            model,
            policy,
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
    step(&mut driver, &mut model, &mut policy);
    kb_cmd(&["checkpoint", "--note", "checkpoint-4-fresh-marker"], &at);
    driver.push(Event::Compact { asked: None });
    step(&mut driver, &mut model, &mut policy);
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "second".into(),
        blocks: Vec::new(),
    });
    step(&mut driver, &mut model, &mut policy);
    let start_texts: Vec<String> = model
        .0
        .seen
        .iter()
        .filter_map(|(_, row)| match row {
            Released::Note { source, text } if source == "session-start" => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(start_texts.len(), 2, "{start_texts:?}");
    assert!(!start_texts[0].contains("checkpoint-4-fresh-marker"));
    assert!(
        start_texts[1].contains("checkpoint-4-fresh-marker"),
        "{}",
        start_texts[1]
    );
    let ws = writfold_kb::workspace::discover(Some(&at), &at)?;
    let ledger_path = writfold_kb::guard::ledger::path(&ws, "s-fresh").ok_or("no ledger")?;
    let ledger_text = std::fs::read_to_string(&ledger_path)?;
    let cut_pos = ledger_text.find("\"event\":\"cut\"").ok_or("no cut line")?;
    let refresh_pos = ledger_text
        .find("\"tool\":\"session-start\"")
        .ok_or("no session-start refresh line")?;
    assert!(refresh_pos > cut_pos, "{ledger_text}");
    Ok(())
}
