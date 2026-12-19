use super::*;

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
