use super::*;
use crate::slash;
use writfold_harness::{
    event::{Spent, Used, View},
    id::AgentId,
};

const ROOM: Room = Room {
    draw: crate::markdown::Draw::Full,
    width: 80,
    measure: |_| 1,
};

fn scene() -> Scene {
    let mut scene = Scene::default();
    scene.apply(&View::AgentAdded {
        agent: AgentId::MAIN,
        parent: None,
        name: "main".into(),
    });
    scene
}

fn spend(scene: &mut Scene, output: u64) {
    let used = Used {
        output: Some(output),
        ..Used::default()
    };
    for row in &mut scene.agents {
        row.spent = Spent {
            used,
            ..Spent::default()
        };
    }
}

#[test]
fn a_time_is_read_at_a_glance() {
    let said = [0, 999, 48_000, 60_000, 920_000, 7_380_000].map(lasted);
    assert_eq!(said, ["0s", "0s", "48s", "1m 00s", "15m 20s", "2h 03m"]);
}

#[test]
fn the_line_says_the_time_and_only_the_tokens_reported_in_this_turn() {
    let mut scene = scene();
    spend(&mut scene, 5_000);
    let turn = Turn::began(&scene, 1_000, 2);
    let rows = |scene: &Scene, now, still| turn.rows(scene, now, (still, true), ROOM);
    let first = rows(&scene, 1_000, false);
    assert_eq!(first[0].text, "· Thinking… (0s)");
    assert_eq!(
        first[1].text,
        "  Tip: /diff shows the work tree against HEAD"
    );
    spend(&mut scene, 35_600);
    let later = rows(&scene, 921_000, true);
    assert_eq!(later[0].text, "✻ Thinking… (15m 20s · ↓ 30.6k tokens)");
    assert_eq!(
        turn.rows(&scene, 0, (true, false), ROOM).len(),
        1,
        "tips are off"
    );
    // It moves, unless motion is off.
    let shape = |now, still| rows(&scene, now, still)[0].text.chars().next();
    assert_ne!(shape(1_000, false), shape(1_000 + BEAT_MS, false));
    assert_eq!(shape(1_000, true), shape(1_000 + BEAT_MS, true));
    assert_eq!(
        turn.closed(&scene, 921_000),
        "Worked for 15m 20s · ↓ 30.6k tokens"
    );
}

#[test]
fn the_word_is_what_the_turn_is_at() {
    let mut scene = scene();
    assert_eq!(scene.phase(), Phase::Thinking);
    scene.apply(&View::Delta {
        agent: AgentId::MAIN,
        text: "Hel".into(),
    });
    assert_eq!(scene.phase(), Phase::Writing);
}

#[test]
fn a_wait_for_a_busy_provider_is_said_until_it_is_over() {
    let mut scene = scene();
    let turn = Turn::began(&scene, 0, 0);
    let line = |scene: &Scene| turn.rows(scene, 2_000, (true, false), ROOM)[0].text.clone();
    let rest = |seconds| View::Resting {
        agent: AgentId(1),
        seconds,
    };
    scene.apply(&rest(5));
    assert_eq!(
        line(&scene),
        "✻ The provider is busy, asking again in 5s… (2s)"
    );
    scene.apply(&rest(0));
    assert_eq!(line(&scene), "✻ Thinking… (2s)");
    scene.apply(&rest(5));
    scene.apply(&View::TurnEnded {
        agent: AgentId(1),
        how: writfold_harness::turn::Ended::Interrupted,
    });
    assert_eq!(scene.phase(), Phase::Thinking, "an interrupt ends the wait");
}

/// A tip that names a command the list does not have would be a lie.
#[test]
fn every_command_a_tip_names_exists() {
    for tip in TIPS.iter().filter(|tip| tip.starts_with('/')) {
        let word = tip.split(' ').next().unwrap_or_default();
        assert!(slash::names().any(|name| name == word), "{tip}");
    }
}
