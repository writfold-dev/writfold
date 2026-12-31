//! The mock demo, laid out: what is committed, what stays live, and how
//! much layout a frame costs.
use super::*;
use crate::{damage, scene::Scene};
use writfold_harness::{
    drive::{Driver, Ports},
    engine::Engine,
    event::{Command, Event, View},
    mock::demo,
};

fn one(_: char) -> usize {
    1
}

const ROOM: Room = Room {
    draw: crate::cells::Draw::Full,
    width: 72,
    measure: one,
};

/// Every view of the demo, grouped by the event that caused it.
fn demo_views() -> Vec<Vec<View>> {
    let (mut engine, first) = Engine::new();
    let (mut model, mut policy, tools) = (demo::model(), demo::policy(), demo::tools());
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: demo::PROMPT.to_owned(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    let mut steps = vec![
        first
            .into_iter()
            .filter_map(|command| match command {
                Command::Show(view) => Some(view),
                _ => None,
            })
            .collect::<Vec<_>>(),
    ];
    while let Some(views) = driver.pump(&mut engine, &mut ports) {
        steps.push(views);
    }
    steps
}

#[test]
fn committed_rows_are_written_once_and_the_painted_region_follows_by_patches() {
    let mut scene = Scene::default();
    let mut composer = Composer::default();
    let (mut scrollback, mut painted) = (Vec::new(), Vec::new());
    for views in demo_views() {
        for view in &views {
            scene.apply(view);
        }
        let frame = composer.compose(&scene, ROOM, 12);
        scrollback.extend(frame.commit);
        let patches = damage::diff(&painted, &frame.live);
        damage::apply(&mut painted, &patches);
        assert_eq!(painted, frame.live);
        assert!(frame.live.len() <= 12);
    }
    let text: Vec<&str> = scrollback.iter().map(|line| line.text.as_str()).collect();
    let all = text.join("\n");
    assert!(all.starts_with("❯ Restore the 5 ms default"), "{all}");
    assert!(
        all.contains("✗ refused at pre-tool by rule guidelines-first"),
        "{all}"
    );
    assert!(all.contains("next: read docs/rust.md"), "{all}");
    assert!(all.contains("● Edit(src/config.rs)"), "{all}");
    assert!(all.contains("✗ refused at stop"), "{all}");
    assert!(all.contains("ledger:kb:gate:run:unit"), "{all}");
    assert!(painted.is_empty(), "everything settled: {painted:?}");
    for width in text.iter().map(|row| row.chars().count()) {
        assert!(width <= ROOM.width);
    }
}

#[test]
fn a_frame_lays_out_only_blocks_that_changed() {
    let mut scene = Scene::default();
    let mut composer = Composer::default();
    let mut changed = 0_u64;
    for views in demo_views() {
        for view in &views {
            scene.apply(view);
        }
        let before = composer.cache.laid_out;
        composer.compose(&scene, ROOM, 12);
        composer.compose(&scene, ROOM, 12);
        let cost = composer.cache.laid_out - before;
        assert!(
            cost <= views.len() as u64 + 1,
            "{cost} layouts for {} views",
            views.len()
        );
        changed += cost;
    }
    assert!(changed > 0);
}
