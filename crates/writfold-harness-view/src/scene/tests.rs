use super::*;

use writfold_harness::id::RequestId;

fn refused_stop(agent: AgentId, fix: &str) -> View {
    View::Refused {
        agent,
        call: None,
        site: Site::Stop,
        reason: "owed".into(),
        fix: Some(fix.into()),
        head: None,
        parts: None,
    }
}

/// An unsettled end keeps what it owes in the status; a settled one,
/// or a new prompt, does not (#467).
#[test]
fn an_unsettled_end_keeps_what_is_owed() {
    let main = AgentId::MAIN;
    let mut scene = Scene::default();
    scene.apply(&View::AgentAdded {
        agent: main,
        parent: None,
        name: "main".into(),
    });
    scene.apply(&View::Prompt {
        agent: main,
        text: "go".into(),
    });
    scene.apply(&refused_stop(main, "writfold kb find"));
    scene.apply(&refused_stop(main, "writfold kb gate run unit"));
    scene.apply(&View::TurnEnded {
        agent: main,
        how: Ended::Unsettled,
    });
    let status = |scene: &Scene| scene.agents.first().map(|row| row.status.clone());
    assert_eq!(
        status(&scene).as_deref(),
        Some("ended with work owed; next: writfold kb gate run unit")
    );
    scene.apply(&View::Prompt {
        agent: main,
        text: "again".into(),
    });
    scene.apply(&View::TurnEnded {
        agent: main,
        how: Ended::Unsettled,
    });
    assert_eq!(status(&scene).as_deref(), Some("ended with work owed"));
}

/// The status box counts calls that ended with no outcome, and says
/// what is owed until the turn settles or a new prompt comes (#560).
#[test]
fn the_scene_counts_uncertain_calls_and_keeps_what_is_owed() {
    let main = AgentId::MAIN;
    let mut scene = Scene::default();
    scene.apply(&View::AgentAdded {
        agent: main,
        parent: None,
        name: "main".into(),
    });
    scene.apply(&View::Prompt {
        agent: main,
        text: "go".into(),
    });
    assert!(scene.working(main));
    scene.apply(&View::CallStarted {
        agent: main,
        call: CallId(1),
        tool: "run".into(),
        subject: "cargo test".into(),
    });
    scene.apply(&View::CallFinished {
        call: CallId(1),
        status: Status::Error,
        trailer: UNCERTAIN.into(),
    });
    scene.apply(&View::CallStarted {
        agent: main,
        call: CallId(2),
        tool: "read".into(),
        subject: "a".into(),
    });
    scene.apply(&View::CallFinished {
        call: CallId(2),
        status: Status::Ok,
        trailer: "# coverage=complete source=a record=r".into(),
    });
    assert_eq!(scene.uncertain(), 1);
    scene.apply(&refused_stop(main, "writfold kb find"));
    assert_eq!(scene.owes(main), Some("writfold kb find"));
    scene.apply(&View::TurnEnded {
        agent: main,
        how: Ended::Settled,
    });
    assert_eq!(scene.owes(main), None);
    assert!(!scene.working(main));
}

fn running(agent: AgentId) -> Scene {
    let mut scene = Scene::default();
    scene.apply(&View::AgentAdded {
        agent,
        parent: None,
        name: "main".into(),
    });
    scene.apply(&View::Prompt {
        agent,
        text: "go".into(),
    });
    scene
}

/// What the stop's refusal named as the one next step, once done, is no
/// longer owed: the status line reads the owed state again after the
/// call settles (the gate was met, the footer still said it was owed).
#[test]
fn the_owed_step_is_met_when_the_call_that_was_named_settles() {
    let main = AgentId::MAIN;
    let mut scene = running(main);
    scene.apply(&refused_stop(main, "kb gate run unit"));
    assert_eq!(scene.owes(main), Some("kb gate run unit"));
    scene.apply(&View::CallStarted {
        agent: main,
        call: CallId(7),
        tool: "kb".into(),
        subject: "gate run unit".into(),
    });
    assert!(scene.owes(main).is_some(), "not met while it runs");
    scene.apply(&View::CallFinished {
        call: CallId(7),
        status: Status::Ok,
        trailer: "complete".into(),
    });
    assert_eq!(scene.owes(main), None);
}

#[test]
fn another_call_or_a_failed_one_does_not_meet_what_is_owed() {
    let main = AgentId::MAIN;
    let mut scene = running(main);
    scene.apply(&refused_stop(main, "kb gate run unit"));
    for (call, tool, subject, status) in [
        (1, "read", "src/a.rs", Status::Ok),
        (2, "kb", "gate run unit", Status::Error),
    ] {
        scene.apply(&View::CallStarted {
            agent: main,
            call: CallId(call),
            tool: tool.into(),
            subject: subject.into(),
        });
        scene.apply(&View::CallFinished {
            call: CallId(call),
            status,
            trailer: String::new(),
        });
    }
    assert_eq!(scene.owes(main), Some("kb gate run unit"));
}

/// While a request waits for the operator the footer says so, not the
/// last call's head.
#[test]
fn the_footer_says_it_waits_for_the_operator_while_a_request_is_open() {
    let main = AgentId::MAIN;
    let mut scene = running(main);
    scene.apply(&View::CallStarted {
        agent: main,
        call: CallId(3),
        tool: "ask".into(),
        subject: "Which default?".into(),
    });
    assert_eq!(scene.doing(main), "Ask(Which default?)");
    scene.apply(&View::Asked {
        request: RequestId(1),
        agent: main,
        call: CallId(3),
        place: 0,
        tool: "ask".into(),
        subject: "Which default?".into(),
        argv: None,
        question: None,
    });
    assert_eq!(scene.doing(main), "waiting for the operator");
}
