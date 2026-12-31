//! An obligation carried from an earlier turn (#916): the turn that meets
//! only it again ends at once, unsettled.
use super::*;
use crate::{
    port::{Asked, Policy},
    site::{Parts, Site, Verdict},
};

/// Refuses every stop for one rule, brought in by what `by` says.
struct Owing {
    by: Vec<Option<String>>,
}

impl Policy for Owing {
    fn consult(&mut self, asked: Asked<'_>) -> Verdict {
        if asked.site != Site::Stop {
            return Verdict::pass();
        }
        let mut verdict = Verdict::deny("the tests did not run", "run the tests");
        verdict.parts = Some(Box::new(Parts {
            brought: self.by.clone(),
            ..Parts::default()
        }));
        verdict
    }
}

/// One turn: how many requests it made, how it ended, and whether its last
/// refusal was shown as carried.
fn turn(engine: &mut Engine, by: &[Option<&str>]) -> (usize, Option<Ended>, bool) {
    let mut model = crate::mock::ScriptedModel::default();
    let mut policy = Owing {
        by: by.iter().map(|one| one.map(str::to_owned)).collect(),
    };
    let tools = crate::mock::demo::tools();
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go on".to_owned(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    let shown = driver.settle(engine, &mut ports, 10_000);
    let refused = (shown.iter())
        .filter(|view| matches!(view, View::Refused { .. }))
        .count();
    let ended = shown.iter().find_map(|view| match view {
        View::TurnEnded { how, .. } => Some(*how),
        _ => None,
    });
    let carried = shown
        .iter()
        .any(|view| matches!(view, View::Refused { parts: Some(parts), .. } if parts.carried));
    // Every request here ends in one refused stop.
    (refused, ended, carried)
}

const OWED: Option<Ended> = Some(Ended::Unsettled);

#[test]
fn a_turn_that_owes_only_what_the_last_one_did_costs_one_request() {
    let (mut engine, _) = Engine::new();
    let one = [Some("tests a")];
    assert_eq!(
        turn(&mut engine, &one),
        (3, OWED, false),
        "the first is told"
    );
    assert_eq!(turn(&mut engine, &one), (1, OWED, true));
    assert_eq!(
        turn(&mut engine, &one),
        (1, OWED, true),
        "and it stays carried"
    );
}

#[test]
fn a_new_cause_a_second_rule_and_an_unknown_one_keep_the_bound() {
    for next in [
        vec![Some("tests b")],
        vec![Some("tests a"), Some("notes a")],
        vec![Some("tests a"), None],
        vec![None],
        vec![],
    ] {
        let (mut engine, _) = Engine::new();
        assert_eq!(turn(&mut engine, &[Some("tests a")]).0, 3);
        assert_eq!(turn(&mut engine, &next), (3, OWED, false), "{next:?}");
    }
}
