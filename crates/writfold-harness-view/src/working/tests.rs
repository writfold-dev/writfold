use super::*;
use crate::slash;
use writfold_harness::{
    event::{Spent, Used, View},
    id::AgentId,
};

const ROOM: Room = Room {
    draw: crate::cells::Draw::Full,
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

/// A tip that names a command the list does not have would be a lie.
#[test]
fn every_command_a_tip_names_exists() {
    for tip in TIPS.iter().filter(|tip| tip.starts_with('/')) {
        let word = tip.split(' ').next().unwrap_or_default();
        assert!(slash::names().any(|name| name == word), "{tip}");
    }
}

/// The line says how the turn ended, and what did not go well stands out in
/// the transcript.
#[test]
fn the_closing_line_says_how_the_turn_ended() {
    use writfold_harness::turn::Ended;
    let held = "Stopped after 2s: a result could not be recorded";
    for (how, broke, want) in [
        (Ended::Settled, false, "Worked for 2s"),
        (Ended::Interrupted, false, "Stopped by you after 2s"),
        (Ended::Interrupted, true, "Failed after 2s"),
        (Ended::Unsettled, false, "Ended with work owed after 2s"),
        (Ended::Declined, false, "Prompt refused"),
        (Ended::Held, false, held),
    ] {
        let mut scene = scene();
        let turn = Turn::began(&scene, 0, 0);
        if broke {
            scene.apply(&View::RequestFailed {
                agent: AgentId::MAIN,
                request: 1,
                reason: "the server answered 500".into(),
            });
        }
        scene.apply(&View::TurnEnded {
            agent: AgentId::MAIN,
            how,
        });
        let words = turn.closed(&scene, 2_000);
        assert_eq!(words, want);
        scene.closing_note(&words);
        let last = scene.blocks.last();
        let rows = last.map(|block| crate::layout::lines(block, ROOM));
        let toned: Vec<(Tone, String)> = (rows.iter().flatten())
            .flat_map(|row| row.runs())
            .filter(|(tone, _)| matches!(tone, Tone::Bad | Tone::Warn))
            .map(|(tone, text)| (tone, text.to_owned()))
            .collect();
        let stressed = match how {
            _ if broke => Some((Tone::Bad, "Failed")),
            Ended::Unsettled => Some((Tone::Warn, "Ended with work owed")),
            Ended::Held => Some((Tone::Bad, held)),
            Ended::Settled | Ended::Interrupted | Ended::Declined => None,
        };
        let stressed: Vec<(Tone, String)> = (stressed.into_iter())
            .map(|(tone, text)| (tone, text.to_owned()))
            .collect();
        assert_eq!(toned, stressed, "{want}");
    }
}

/// A turn with no request left says so in its last row and the status, in a
/// tone that stands out, until the next prompt (#1581).
#[test]
fn a_turn_out_of_requests_is_not_closed_as_work_done() {
    use writfold_harness::turn::Ended;
    let mut scene = scene();
    let turn = Turn::began(&scene, 0, 0);
    scene.apply(&View::OutOfRequests(100));
    scene.apply(&View::TurnEnded {
        agent: AgentId::MAIN,
        how: Ended::Interrupted,
    });
    let words = turn.closed(&scene, 2_000);
    let want = "ended: out of requests (100) · a prompt goes on · after 2s";
    assert_eq!(words, want);
    scene.apply(&View::Prompt {
        agent: AgentId::MAIN,
        text: "go on".into(),
        places: Vec::new(),
        blocks: Vec::new(),
    });
    assert!(!turn.closed(&scene, 2_000).contains("out of requests"));
}

/// A child's row says where it ran once it ended (#1585).
#[test]
fn an_ended_childs_row_says_where_it_ran() {
    use writfold_harness::turn::Ended;
    let mut scene = scene();
    let child = AgentId(1);
    scene.apply(&View::AgentAdded {
        agent: child,
        parent: Some(AgentId::MAIN),
        name: "one".into(),
    });
    scene.apply(&View::TurnEnded {
        agent: child,
        how: Ended::Settled,
    });
    let line = "ran in the sandbox · requests 4 of 9";
    scene.apply(&View::Ran(child, line.into()));
    let row = scene.agents.iter().find(|row| row.agent == child);
    assert_eq!(
        row.map(|row| row.status.clone()),
        Some(format!("done · {line}"))
    );
}
