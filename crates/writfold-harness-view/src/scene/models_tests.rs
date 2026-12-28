use super::*;
use crate::cells::Room;
use crate::{
    rows::agent_rows,
    usage::{self, About, Tab},
};
use writfold_harness::event::{Used, View};

fn room(width: usize) -> Room {
    Room {
        draw: crate::cells::Draw::Full,
        width,
        measure: |_| 1,
    }
}

fn choice(id: &str, effort: Option<&str>) -> ModelChoice {
    ModelChoice {
        id: id.into(),
        effort: effort.map(str::to_owned),
    }
}

fn model(scene: &mut Scene, agent: u32, id: &str, effort: Option<&str>) {
    scene.apply(&View::AgentModel {
        agent: AgentId(agent),
        choice: choice(id, effort),
        source: Source::Spawn,
    });
}

fn used(scene: &mut Scene, agent: u32, requests: u64, input: u64) {
    scene.apply(&View::Usage {
        agent: AgentId(agent),
        spent: Spent {
            requests,
            answered: requests,
            failed: 0,
            granted: None,
            used: Used {
                total: Some(input),
                input: Some(input),
                cached: Some(0),
                output: Some(1),
                written: None,
                after: None,
            },
        },
        context: None,
    });
}

/// `main` on `big`, `scout` on `small` at low, `twin` on main's.
fn scene() -> Scene {
    let mut scene = Scene::default();
    let mut add = |agent: u32, parent, name: &str| {
        scene.apply(&View::AgentAdded {
            agent: AgentId(agent),
            parent,
            name: name.to_owned(),
        });
    };
    add(0, None, "main");
    add(1, Some(AgentId::MAIN), "scout");
    add(2, Some(AgentId::MAIN), "twin");
    model(&mut scene, 0, "big", None);
    model(&mut scene, 1, "small", Some("low"));
    model(&mut scene, 2, "big", None);
    for agent in 0..3 {
        scene.apply(&View::AgentStatus {
            agent: AgentId(agent),
            status: "thinking".to_owned(),
        });
        used(&mut scene, agent, 1, 100);
    }
    scene
}

fn text(lines: &[crate::line::Line]) -> String {
    let rows: Vec<&str> = lines.iter().map(|line| line.text.trim_end()).collect();
    rows.join("\n")
}

#[test]
fn a_row_names_a_childs_model_only_when_it_differs_and_drops_it_first() {
    let scene = scene();
    let wide = text(&agent_rows(&scene, room(100), None));
    assert!(
        wide.contains("scout       small·low  RUN   thinking"),
        "{wide}"
    );
    assert!(!wide.contains("twin  big"), "{wide}");
    assert!(!wide.contains("main  big"), "{wide}");
    let narrow = text(&agent_rows(&scene, room(34), None));
    assert!(!narrow.contains("small·low"), "{narrow}");
    assert!(narrow.contains("100"), "the numbers stay: {narrow}");
}

#[test]
fn a_childs_first_row_says_its_model_and_who_named_it() {
    let scene = scene();
    let said: Vec<&str> = (scene.blocks.iter())
        .filter(|block| block.agent == AgentId(1))
        .map(|block| block.head.as_str())
        .collect();
    assert_eq!(said, ["model small · effort low · from the spawn"]);
}

#[test]
fn usage_counts_each_response_on_the_model_it_named() {
    let mut scene = scene();
    // The operator moves the main agent: what it used before stays on `big`.
    scene.apply(&View::Model(choice("next", None)));
    model(&mut scene, 0, "next", None);
    used(&mut scene, 0, 2, 150);
    let ends = |id: &str| {
        let spent = scene.by_model.get(id).copied().unwrap_or_default();
        (spent.answered, spent.failed)
    };
    assert_eq!([ends("big"), ends("next")], [(2, 0), (1, 0)]);
    let sum = |id: &str| {
        let spent = scene.by_model.get(id).copied().unwrap_or_default();
        (spent.requests, spent.used.input)
    };
    assert_eq!(sum("big"), (2, Some(200)));
    assert_eq!(sum("next"), (1, Some(50)));
    assert_eq!(sum("small"), (1, Some(100)));
    let shown = text(&usage::body(
        Tab::Session,
        &scene,
        &About::default(),
        room(100),
    ));
    for line in ["on big", "on next", "on small"] {
        assert!(shown.contains(line), "{line}: {shown}");
    }
    // The model has a column of its own; main's is its last request's (#1130).
    let row = |name: &str| {
        let found = shown
            .lines()
            .find(|line| line.trim_start().starts_with(name));
        found.unwrap_or_default().to_owned()
    };
    assert!(row("scout").contains("small·low"), "{shown}");
    assert!(row("main").contains("next"), "{shown}");
}

/// The table of `/usage` names main's model, that of its last request, and a
/// child's only where it differs from it (#1130).
#[test]
fn the_table_names_the_model_mains_last_request_ran_on() {
    let mut scene = scene();
    let cell = |scene: &Scene, agent: u32| {
        crate::rows::model::Named::recorded(scene, AgentId(agent))
            .map(|named| named.cut(usize::MAX, room(100)))
    };
    let cells = |scene: &Scene| [cell(scene, 0), cell(scene, 1), cell(scene, 2)];
    let said = |text: &str| Some(text.to_owned());
    assert_eq!(cells(&scene), [said("big"), said("small·low"), None]);
    // Chosen anew and not yet asked: the record stands.
    model(&mut scene, 0, "newer", Some("high"));
    assert_eq!(cells(&scene), [said("big"), said("small·low"), None]);
    used(&mut scene, 0, 2, 200);
    assert_eq!(
        cells(&scene),
        [said("newer·high"), said("small·low"), said("big")]
    );
}

/// One row for a choice, what changed first and the effort always named.
#[test]
fn the_row_of_a_choice_says_what_changed_and_names_the_effort() {
    let choice = |id: &str, effort: Option<&str>| ModelChoice {
        id: id.into(),
        effort: effort.map(str::to_owned),
    };
    let rows = |scene: &mut Scene, chosen: ModelChoice| {
        scene.apply(&View::Model(chosen));
        let block = scene.blocks.last();
        block.map(|block| block.head.clone()).unwrap_or_default()
    };
    let mut scene = Scene::default();
    scene.opened(&crate::scene::opening::Opening {
        model: "gpt-6.3-astra".into(),
        ..Default::default()
    });
    for (chosen, want) in [
        (
            choice("gpt-6.3-astra", Some("high")),
            "effort high · gpt-6.3-astra · from the next request",
        ),
        (
            choice("gpt-6.2-sol", None),
            "model gpt-6.2-sol · effort default · from the next request",
        ),
        (
            choice("gpt-6.2-sol", Some("low")),
            "effort low · gpt-6.2-sol · from the next request",
        ),
        (
            choice("gpt-6.2-sol", None),
            "effort default · gpt-6.2-sol · from the next request",
        ),
    ] {
        assert_eq!(rows(&mut scene, chosen), want);
    }
    // What was remembered ends the row of the choice it was said of, once.
    let high = choice("gpt-6.2-sol", Some("high"));
    scene.kept = Some((high.clone(), "remembered for new sessions".into()));
    assert_eq!(
        rows(&mut scene, high.clone()),
        "effort high · gpt-6.2-sol · from the next request · remembered for new sessions"
    );
    assert_eq!(
        rows(&mut scene, high),
        "effort high · gpt-6.2-sol · from the next request"
    );
    // A resumed session's first one is not known to have changed anything.
    let mut resumed = Scene::default();
    assert_eq!(
        rows(&mut resumed, choice("gpt-6.3-astra", Some("low"))),
        "model gpt-6.3-astra · effort low · from the next request"
    );
}

/// A request that failed is counted on the model it named, as an answered
/// one is.
#[test]
fn a_failed_request_is_counted_on_its_model() {
    let mut scene = scene();
    let ends = |scene: &Scene| {
        let spent = scene.by_model.get("big").copied().unwrap_or_default();
        (spent.answered, spent.failed)
    };
    let (answered, failed) = ends(&scene);
    scene.apply(&View::Usage {
        agent: AgentId::MAIN,
        spent: Spent {
            requests: 4,
            answered: 2,
            failed: 2,
            ..Spent::default()
        },
        context: None,
    });
    // Main had one answered before: one more, and two that failed.
    assert_eq!(ends(&scene), (answered + 1, failed + 2));
}
