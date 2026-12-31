//! What a real model adds to the engine: the prompt it is shown, the usage
//! it reports and a response that fails.
use super::*;
use crate::{
    drive::{Driver, Ports},
    mock::{MockPolicy, MockTools, Owed, ScriptedModel},
    port::ModelStep,
};

const MAIN: AgentId = AgentId::MAIN;

fn run(model: &mut ScriptedModel, policy: &mut MockPolicy, prompt: &str) -> (Engine, Vec<View>) {
    let (mut engine, _) = Engine::new();
    let tools = MockTools::default();
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: MAIN,
        text: prompt.to_owned(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model,
        policy,
        tools: &tools,
        journal: None,
    };
    let shown = driver.settle(&mut engine, &mut ports, 100);
    (engine, shown)
}

#[test]
fn the_model_is_shown_the_prompt_once_its_site_passed_it() {
    let mut model = ScriptedModel::default();
    run(&mut model, &mut MockPolicy::default(), "check it");
    assert_eq!(
        model.seen.first(),
        Some(&(
            MAIN,
            Released::Prompt {
                text: "check it".into(),
                blocks: Vec::new()
            }
        ))
    );
}

#[test]
fn a_prompt_the_site_refused_never_reaches_the_model() {
    let mut model = ScriptedModel::default();
    let mut policy = MockPolicy::default();
    policy.owed.push(Owed {
        site: Site::PromptSubmit,
        agent: None,
        kind: None,
        subject: "",
        until: "never",
        reason: "no",
        fix: "none",
        rule: None,
    });
    run(&mut model, &mut policy, "secret plan");
    assert!(model.seen.is_empty());
}

#[test]
fn usage_adds_up_per_agent_in_any_order() {
    let mut model = ScriptedModel::default();
    model.script(
        MAIN,
        vec![
            vec![ModelStep::Done, ModelStep::Usage(crate::event::Used::of(5))],
            vec![],
        ],
    );
    let (_, shown) = run(&mut model, &mut MockPolicy::default(), "go");
    let tokens: Vec<u64> = shown
        .iter()
        .filter_map(|view| match view {
            View::Usage { spent, .. } => spent.used.total,
            _ => None,
        })
        .collect();
    assert_eq!(tokens, [5]);
}

#[test]
fn a_failed_response_interrupts_the_turn_and_is_never_a_finished_one() {
    let mut model = ScriptedModel::default();
    let steps = vec![
        ModelStep::Text("part".into()),
        ModelStep::Failed("cut".into()),
        ModelStep::Done,
    ];
    model.script(MAIN, vec![steps]);
    let mut policy = MockPolicy::default();
    let (engine, shown) = run(&mut model, &mut policy, "go");
    let ended: Vec<_> = shown
        .iter()
        .filter_map(|view| match view {
            View::TurnEnded { how, .. } => Some(*how),
            _ => None,
        })
        .collect();
    assert_eq!(ended, [Ended::Interrupted]);
    assert!(shown.iter().any(
        |v| matches!(v, View::RequestFailed { request: 1, reason, .. } if reason.contains("cut"))
    ));
    assert_eq!(engine.phase(MAIN), Some(Phase::Idle));
    assert!(
        !policy.asked.iter().any(|(site, _)| *site == Site::Stop),
        "the stop site never judged it"
    );
}

#[test]
fn the_prompt_site_is_asked_with_the_prompt_text() {
    let (mut engine, _) = Engine::new();
    let asked = engine.step(Event::Prompt {
        agent: MAIN,
        text: "look at harbor-api".into(),
        blocks: Vec::new(),
    });
    let said = asked.iter().find_map(|command| match command {
        Command::Consult {
            site: Site::PromptSubmit,
            said,
            ..
        } => Some(said.clone()),
        _ => None,
    });
    assert_eq!(said, Some(Some("look at harbor-api".to_owned())));
}
