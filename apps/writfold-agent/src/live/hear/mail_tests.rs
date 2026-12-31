//! Operator mail delivery during an active turn (#919).
use super::*;

#[test]
fn operator_mail_delivers_live_behind_deferred_input_and_updates_scene_row() {
    let mut waiting = Waiting::default();
    waiting
        .later
        .push_back(Msg::Event(Event::Compact { asked: None }));
    let mut after = Vec::new();
    let mail = Event::OperatorMail {
        from: writfold_harness::bus::Sender::Operator,
        id: None,
        to: AgentId(1),
        text: "check edge case".into(),
    };
    assert!(during(&mail, &waiting.later));
    assert_eq!(
        beside(Msg::Event(mail.clone()), &mut waiting, &mut after),
        Some(mail)
    );
    assert_eq!(waiting.later.len(), 1);
    assert!(after.is_empty());

    let mut scene = writfold_harness_view::scene::Scene::default();
    scene.apply(&View::AgentAdded {
        agent: AgentId(1),
        parent: Some(AgentId::MAIN),
        name: "sleeper".into(),
    });
    assert_eq!(scene.mail_waiting(AgentId(1)), 0);
    scene.apply(&View::MailQueued {
        from: writfold_harness::bus::Sender::Operator,
        to: AgentId(1),
        text: "check edge case".into(),
    });
    assert_eq!(scene.mail_waiting(AgentId(1)), 1);
    assert!(scene.blocks.iter().any(|b| {
        b.agent == AgentId(1)
            && b.head
                .contains("queued: delivered with sleeper's next request")
            && b.body.contains("check edge case")
    }));
}
