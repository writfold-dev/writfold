//! The count of uncertain calls (#972): which calls `/status` lists, what
//! it says of one from an earlier sitting, and that the count ends.
use writfold_harness::{
    engine::{STOPPED_READ, UNCERTAIN},
    event::{Count, View},
    id::{AgentId, CallId},
    tool::Status,
};
use writfold_harness_view::scene::Scene;

fn stopped(scene: &mut Scene, call: u64, subject: &str, trailer: &str) {
    scene.apply(&View::CallStarted {
        agent: AgentId::MAIN,
        call: CallId(call),
        tool: "run".into(),
        subject: subject.into(),
    });
    scene.apply(&View::CallFinished {
        pictures: Vec::new(),
        call: CallId(call),
        status: Status::Error,
        trailer: trailer.into(),
        did: Vec::new(),
    });
}

#[test]
fn only_a_call_that_could_write_is_listed_and_the_count_ends() {
    let mut scene = Scene::default();
    stopped(&mut scene, 1, "git log", STOPPED_READ);
    assert_eq!(scene.uncertain(), 0);
    stopped(&mut scene, 2, "cargo fmt", UNCERTAIN);
    let listed = |scene: &Scene| {
        (scene.unsure().iter())
            .map(|one| (one.call.0, one.head.clone(), one.earlier))
            .collect::<Vec<_>>()
    };
    assert_eq!(listed(&scene), [(2, "Run(cargo fmt)".to_owned(), false)]);
    scene.apply(&View::Uncertain(Count::Carried));
    stopped(&mut scene, 3, "git push", UNCERTAIN);
    assert_eq!(
        listed(&scene),
        [
            (2, "Run(cargo fmt)".to_owned(), true),
            (3, "Run(git push)".to_owned(), false)
        ]
    );
    scene.apply(&View::Uncertain(Count::Dismissed));
    assert_eq!(scene.uncertain(), 0);
}

/// The row under the block of `call`, as the transcript draws it.
fn row(scene: &Scene, call: u64) -> String {
    let blocks = scene.blocks.iter();
    let block = blocks.rev().find(|block| block.call == Some(CallId(call)));
    let mut out = Vec::new();
    if let Some(block) = block {
        let room = writfold_harness_view::cells::Room {
            width: 100,
            measure: writfold_harness_view::tape::cells,
            draw: writfold_harness_view::cells::Draw::Full,
        };
        writfold_harness_view::result::closing(block, room, false, &mut out);
    }
    out.iter()
        .map(|line| line.text.trim().to_owned())
        .collect::<Vec<_>>()
        .join("|")
}

#[test]
fn a_call_a_resume_reconciled_is_not_counted_whenever_it_is_closed() {
    let settle = |scene: &mut Scene, call: u64| {
        scene.apply(&View::Reconciled {
            call: CallId(call),
            receipt: "runs/r/gates/quick-1.json".into(),
        });
    };
    let mut scene = Scene::default();
    // Closed by the replay of an earlier sitting, then said to be settled.
    stopped(&mut scene, 1, "git push", UNCERTAIN);
    stopped(&mut scene, 2, "cargo fmt", UNCERTAIN);
    assert_eq!(scene.uncertain(), 2);
    settle(&mut scene, 1);
    let calls = |scene: &Scene| {
        scene
            .unsure()
            .iter()
            .map(|one| one.call.0)
            .collect::<Vec<_>>()
    };
    assert_eq!(calls(&scene), [2]);
    assert_eq!(
        row(&scene, 1),
        "⎿ interrupted · its gate filed runs/r/gates/quick-1.json"
    );
    assert_eq!(row(&scene, 2), "⎿ interrupted · changes unknown");
    // Settled by this resume, and closed by its interrupt afterwards.
    settle(&mut scene, 3);
    stopped(&mut scene, 3, "git tag", UNCERTAIN);
    assert_eq!(calls(&scene), [2]);
    assert_eq!(
        row(&scene, 3),
        "⎿ interrupted · its gate filed runs/r/gates/quick-1.json"
    );
    // A call that returned keeps what it said, settled or not.
    settle(&mut scene, 4);
    stopped(&mut scene, 4, "git log", STOPPED_READ);
    assert_eq!(
        row(&scene, 4),
        "⎿ interrupted · it could not write; output unknown"
    );
    stopped(&mut scene, 5, "git status", STOPPED_READ);
    settle(&mut scene, 5);
    assert_eq!(
        row(&scene, 5),
        "⎿ interrupted · it could not write; output unknown"
    );
    scene.apply(&View::Uncertain(Count::Carried));
    assert_eq!(calls(&scene), [2]);
}

#[test]
fn a_call_whose_attempt_was_abandoned_is_not_counted_whenever_it_is_closed() {
    let mut scene = Scene::default();
    // Closed as uncertain, then abandoned by the operator's answer.
    stopped(&mut scene, 1, "kb gate run quick", UNCERTAIN);
    stopped(&mut scene, 2, "cargo fmt", UNCERTAIN);
    assert_eq!(scene.uncertain(), 2);
    scene.apply(&View::Abandoned(CallId(1)));
    assert_eq!(scene.uncertain(), 1);
    let failed = "⎿ interrupted · its attempt was recorded as failed";
    assert_eq!(row(&scene, 1), failed);
    assert_eq!(row(&scene, 2), "⎿ interrupted · changes unknown");
    // Said by a resume first, and closed by its interrupt afterwards.
    scene.apply(&View::Abandoned(CallId(3)));
    stopped(&mut scene, 3, "kb gate run quick", UNCERTAIN);
    assert_eq!(scene.uncertain(), 1);
    assert_eq!(row(&scene, 3), failed);
}
