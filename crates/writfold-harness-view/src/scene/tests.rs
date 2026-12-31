use super::*;
use writfold_harness::site::Site;

use writfold_harness::{engine::UNCERTAIN, id::RequestId, tool::Status};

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
        places: Vec::new(),
        blocks: Vec::new(),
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
        places: Vec::new(),
        blocks: Vec::new(),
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
        places: Vec::new(),
        blocks: Vec::new(),
    });
    assert!(scene.working(main));
    scene.apply(&View::CallStarted {
        agent: main,
        call: CallId(1),
        tool: "run".into(),
        subject: "cargo test".into(),
    });
    scene.apply(&View::CallFinished {
        pictures: Vec::new(),
        did: Vec::new(),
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
        pictures: Vec::new(),
        did: Vec::new(),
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
        places: Vec::new(),
        blocks: Vec::new(),
    });
    scene
}

/// The footer shows what the policy says is owed, read again after a call
/// settles. A settled call, even the one `next:` named and even exiting 0,
/// changes nothing by itself: only the policy's answer does.
#[test]
fn what_is_owed_changes_only_with_the_policys_answer() {
    let main = AgentId::MAIN;
    let mut scene = running(main);
    scene.apply(&refused_stop(main, "kb gate run unit"));
    scene.apply(&View::CallStarted {
        agent: main,
        call: CallId(7),
        tool: "kb".into(),
        subject: "gate run unit".into(),
    });
    scene.apply(&View::CallFinished {
        pictures: Vec::new(),
        did: Vec::new(),
        call: CallId(7),
        status: Status::Ok,
        trailer: "complete".into(),
    });
    assert_eq!(
        scene.owes(main),
        Some("kb gate run unit"),
        "the named call exited 0, the gate is still unmet: still owed"
    );
    scene.apply(&View::Owes {
        agent: main,
        what: Some("kb gate run unit".into()),
    });
    assert_eq!(scene.owes(main), Some("kb gate run unit"));
    scene.apply(&View::Owes {
        agent: main,
        what: Some("read docs/rust.md".into()),
    });
    assert_eq!(scene.owes(main), Some("read docs/rust.md"));
    scene.apply(&View::Owes {
        agent: main,
        what: None,
    });
    assert_eq!(scene.owes(main), None);
}

/// Words from the wire are painted at once; the engine's text then
/// replaces them, so the final text is the reply's however it was chunked,
/// and a later reply of the same agent starts a new block.
#[test]
fn deltas_are_painted_and_replaced_by_the_text_that_follows() {
    let main = AgentId::MAIN;
    let delta = |text: &str| View::Delta {
        agent: main,
        text: text.into(),
    };
    for pieces in [
        vec!["Caf", "é is", " open."],
        vec!["Café is open."],
        vec!["C", "a", "f"],
    ] {
        let mut scene = Scene::default();
        for piece in &pieces {
            scene.apply(&delta(piece));
        }
        let said: String = pieces.concat();
        let body = |scene: &Scene| scene.blocks.last().map(|b| b.body.clone());
        assert_eq!(body(&scene), Some(said.clone()), "painted as it arrives");
        scene.apply(&View::Text {
            agent: main,
            text: "Café is open.".into(),
        });
        assert_eq!(body(&scene), Some("Café is open.".into()), "then the reply");
        assert_eq!(scene.blocks.len(), 1);
        assert!(scene.blocks.last().is_some_and(|b| !b.live));
    }
    // Two agents stream at once without mixing.
    let (a, b) = (AgentId(1), AgentId(2));
    let mut scene = Scene::default();
    for (agent, text) in [(a, "one "), (b, "two "), (a, "more")] {
        scene.apply(&View::Delta {
            agent,
            text: text.into(),
        });
    }
    let of = |agent| {
        scene
            .blocks
            .iter()
            .find(|block| block.agent == agent)
            .map(|block| block.body.clone())
    };
    assert_eq!(
        (of(a), of(b)),
        (Some("one more".into()), Some("two ".into()))
    );
}

/// Output is shown as its rows, not double-spaced, tabs as spaces; and when
/// a call returns the status says the model is waited for, not the call.
#[test]
fn output_keeps_its_rows_and_a_finished_call_leaves_the_status() {
    let main = AgentId::MAIN;
    let call = writfold_harness::id::CallId(1);
    let mut scene = Scene::default();
    scene.apply(&View::AgentAdded {
        agent: main,
        parent: None,
        name: "main".into(),
    });
    scene.apply(&View::Prompt {
        agent: main,
        text: "go".into(),
        places: Vec::new(),
        blocks: Vec::new(),
    });
    scene.started(main, call, "run", "make");
    scene.output(call, "one\n");
    scene.output(call, "\ttwo\n\nfour\n");
    let block = scene.blocks.last().map(|b| (b.body.as_str(), b.lines));
    assert_eq!(
        block,
        Some((
            format!("one\n{}two\n\nfour\n", crate::tab::CELLS).as_str(),
            4
        ))
    );
    let status = |scene: &Scene| scene.agents.first().map(|row| row.status.clone());
    assert_eq!(status(&scene).as_deref(), Some("Run(make)"));
    scene.finished(call, Status::Ok, "", &[Did::Exit(Some(0))], &[]);
    assert_eq!(status(&scene).as_deref(), Some("thinking"));
}

/// #871: slow and stuck looked the same.
#[test]
fn a_running_call_says_how_long_it_has_taken_and_a_finished_one_does_not() {
    let mut scene = Scene::default();
    let call = CallId(7);
    scene.apply(&View::CallStarted {
        agent: AgentId::MAIN,
        call,
        tool: "run".into(),
        subject: "sleep 90".into(),
    });
    let room = crate::cells::Room {
        draw: crate::cells::Draw::Full,
        width: 60,
        measure: |_| 1,
    };
    let rows = |scene: &Scene| -> Vec<String> {
        let block = scene.blocks.last();
        let lines = block.map(|block| crate::layout::lines(block, room));
        lines
            .unwrap_or_default()
            .into_iter()
            .map(|line| line.text)
            .collect()
    };
    assert!(!scene.clock(10_000), "it has just begun");
    assert!(!scene.clock(12_999), "a short call says nothing");
    assert_eq!(rows(&scene), ["\u{25cf} Run(sleep 90)"]);
    assert!(scene.clock(13_000));
    assert!(!scene.clock(13_400), "the same second is the same picture");
    assert!(scene.clock(75_000));
    assert_eq!(
        rows(&scene),
        ["\u{25cf} Run(sleep 90)", "  \u{23bf} running \u{b7} 1m 05s"]
    );
    scene.apply(&View::CallFinished {
        pictures: Vec::new(),
        call,
        status: Status::Ok,
        trailer: String::new(),
        did: Vec::new(),
    });
    assert!(!scene.clock(80_000));
    assert!(!rows(&scene).iter().any(|row| row.contains("running")));
}

/// `/status` counts the permission requests by what each asked for (#1295).
#[test]
fn status_counts_the_requests_by_reach() {
    let mut scene = Scene::default();
    for (request, rung) in [
        (1, "no sandbox"),
        (2, "the network and folders"),
        (3, "folders"),
    ] {
        let detail = writfold_harness::detail::Detail {
            rung: rung.into(),
            ..Default::default()
        };
        scene.apply(&View::Asked {
            request: RequestId(request),
            agent: AgentId::MAIN,
            call: CallId(request),
            place: 0,
            tool: "run".into(),
            subject: "make".into(),
            argv: None,
            question: None,
            detail: Box::new(detail),
        });
        scene.apply(&View::Closed {
            request: RequestId(request),
            how: writfold_harness::event::Closure::Answered,
            answer: None,
        });
    }
    let (_, facts) = crate::report::status(&scene, &crate::report::Stands::default());
    let asked = facts.iter().find(|fact| fact.label == "asked");
    assert_eq!(
        asked.map(|fact| fact.text.as_str()),
        Some("3 requests · folders 2 · no sandbox 1 · the network 1")
    );
}

/// A request the provider refuses for what it holds says the way out that
/// works, once, and only where there is one.
#[test]
fn a_refused_request_says_once_that_a_rewind_takes_it_back() {
    let failed = |agent: AgentId, reason: &str| View::RequestFailed {
        agent,
        request: 1,
        reason: reason.into(),
    };
    let rows = |views: &[View]| {
        let mut scene = Scene::default();
        for view in views {
            scene.apply(view);
        }
        let text = format!("{:?}", scene.blocks);
        text.matches("esc esc").count()
    };
    for code in ["400", "413", "422"] {
        let why = format!("the provider answered {code}: no");
        assert_eq!(rows(&[failed(AgentId::MAIN, &why)]), 1, "{code}");
        let twice = [failed(AgentId::MAIN, &why), failed(AgentId::MAIN, &why)];
        assert_eq!(rows(&twice), 1, "{code}");
        // A child cannot be rewound, and does not use up the one time.
        let child = [failed(AgentId(1), &why), failed(AgentId::MAIN, &why)];
        assert_eq!(rows(&child), 1, "{code}");
        assert_eq!(rows(&[failed(AgentId(1), &why)]), 0, "{code}");
    }
    for why in [
        "the provider answered 401: no",
        "the provider answered 429: no",
        "the provider answered 500: no",
        "interrupted",
        "the stream stopped inside a frame",
    ] {
        assert_eq!(rows(&[failed(AgentId::MAIN, why)]), 0, "{why}");
    }
}

#[test]
fn mid_turn_compacted_report_says_inside_a_turn_and_stated_size() {
    let mut scene = Scene::default();
    scene.apply(&View::Compacted {
        agent: AgentId::MAIN,
        cut: writfold_harness::event::Compacted {
            asked: false,
            inside: true,
            dropped: 212,
            kept: 8,
            prompts: 3,
            rows: vec!["session-start".into(), "goal".into()],
            summary: Ok(1_500),
            was: Some(212_400),
            estimated: 38_600,
        },
    });
    assert!(scene.blocks.last().is_some_and(|block| {
        block.head == "context cut · inside a turn"
            && block.facts.first().is_some_and(|fact| {
                fact.text
                    .contains("about 251,000 tokens: 212,400 reported, the rest estimated")
            })
    }));
}
