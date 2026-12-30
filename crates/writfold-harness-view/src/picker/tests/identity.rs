//! Identity and retirement edge cases for the agent picker (#530, #1906).
use super::*;

fn add_working(s: &mut Scene, agent: AgentId, parent: Option<AgentId>, name: &str) {
    s.apply(&View::AgentAdded {
        agent,
        parent,
        name: name.into(),
    });
    s.apply(&View::AgentStatus {
        agent,
        status: "working".into(),
    });
}

/// Focus is an identity (#530): pressing `x` (Stop) or `m` (Mail) in the same
/// pass as a sibling's `AgentAdded` that shifts row indices above the focused
/// agent still targets the originally focused `AgentId`, never the new row at
/// the old index.
#[test]
fn stop_and_mail_hit_focused_agent_when_sibling_added_in_same_pass() {
    let mut s = Scene::default();
    add_working(&mut s, AgentId::MAIN, None, "main");
    add_working(&mut s, id(1), Some(AgentId::MAIN), "first");
    add_working(&mut s, id(2), Some(AgentId::MAIN), "target");

    let mut picker = Picker::default();
    picker.key(Key::Down, &ids(&s));
    picker.key(Key::Down, &ids(&s));
    assert_eq!(picker.focus, Some(ag(2)));

    // Same pass: a child under `first` arrives, shifting `target` to index 3.
    add_working(&mut s, id(3), Some(id(1)), "inserted-above");
    assert_eq!(ids(&s), [ag(0), ag(1), ag(3), ag(2)]);
    assert_eq!(picker.key(Key::Stop, &ids(&s)), None);
    assert_eq!(picker.confirm, Some(ag(2)));

    // Another sibling arrives under `first` before `y`, shifting `target` to index 4.
    add_working(&mut s, id(4), Some(id(1)), "inserted-above-2");
    assert_eq!(ids(&s), [ag(0), ag(1), ag(3), ag(4), ag(2)]);
    assert_eq!(picker.key(Key::Yes, &ids(&s)), Some(Action::Stop(id(2))));

    // Same identity guarantee for mail (`m` then `Send`).
    assert_eq!(picker.key(Key::Mail, &ids(&s)), None);
    assert_eq!(picker.mailing, Some(id(2)));
    add_working(&mut s, id(5), Some(id(1)), "inserted-above-3");
    assert_eq!(picker.key(Key::Send, &ids(&s)), Some(Action::Mail(id(2))));
}

/// While reading an opened child that retired (#1906), pressing `x` or `m`
/// does nothing and keeps the opened transcript in focus until the user moves.
#[test]
fn retired_opened_child_ignores_stop_and_mail_without_jumping_focus() {
    let mut s = scene();
    let mut picker = Picker::default();
    picker.key(Key::Down, &ids(&s));
    picker.key(Key::Enter, &ids(&s));
    assert_eq!((picker.mode, picker.focus), (Mode::Open, Some(ag(1))));

    s.apply(&View::TurnEnded {
        agent: id(1),
        how: Ended::Settled,
    });
    assert!(!picker.settle(&ids(&s)));
    assert_eq!((picker.mode, picker.focus), (Mode::Open, Some(ag(1))));

    assert_eq!(picker.key(Key::Stop, &ids(&s)), None);
    assert_eq!(picker.confirm, None);
    assert_eq!((picker.mode, picker.focus), (Mode::Open, Some(ag(1))));

    assert_eq!(picker.key(Key::Mail, &ids(&s)), None);
    assert_eq!(picker.mailing, None);
    assert_eq!((picker.mode, picker.focus), (Mode::Open, Some(ag(1))));

    assert_eq!(picker.key(Key::Esc, &ids(&s)), None);
    assert_eq!(picker, Picker::default());
}
