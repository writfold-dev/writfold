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
