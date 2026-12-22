use super::*;
use writfold_harness::{
    event::{Spent, View},
    id::AgentId,
};

fn asked(reasons: &[&str]) -> Scene {
    let agent = AgentId::MAIN;
    let mut scene = Scene::default();
    scene.apply(&View::AgentAdded {
        agent,
        parent: None,
        name: "main".into(),
    });
    for (request, reason) in (1..).zip(reasons) {
        let spent = Spent {
            requests: request,
            ..Spent::default()
        };
        scene.apply(&View::Usage {
            agent,
            spent,
            context: None,
        });
        scene.apply(&View::RequestFailed {
            agent,
            request,
            reason: (*reason).to_owned(),
        });
    }
    scene
}

/// The plan's line repeats what a refusal for the limit said and names its
/// request; another failure is not one, and no time is said that the
/// provider did not say.
#[test]
fn a_refusal_for_the_limit_is_named_with_its_words() {
    let code = "subscription_sharing_usage_limit_exceeded";
    let said = plan::told(code, Some("Resets at 14:00.")).unwrap_or_default();
    let bare = plan::told(code, None).unwrap_or_default();
    let found = refused(&asked(&["the connection was lost", &said, "status 500"]));
    let (name, request, words) = found.unwrap_or_default();
    assert_eq!((name.as_str(), request), ("main", 2));
    assert!(words.starts_with("Resets at 14:00."), "{words}");
    let silent = refused(&asked(&[&bare])).unwrap_or_default().2;
    assert!(!silent.contains("eset"), "{silent}");
    assert_eq!(refused(&asked(&["status 500"])), None);
}
