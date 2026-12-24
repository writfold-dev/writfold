use super::*;
use writfold_harness::{event::View, turn::Ended};

fn agent(n: u32) -> AgentId {
    AgentId(n)
}

/// The row of agent `n`.
fn id(n: u32) -> Item {
    Item::Agent(AgentId(n))
}

/// main, with children a (1) and b (2), and c (3) under a.
fn scene() -> Scene {
    let mut scene = Scene::default();
    let add = |scene: &mut Scene, agent, parent, name: &str| {
        scene.apply(&View::AgentAdded {
            agent,
            parent,
            name: name.into(),
        });
        scene.apply(&View::AgentStatus {
            agent,
            status: "working".into(),
        });
    };
    add(&mut scene, AgentId::MAIN, None, "main");
    add(&mut scene, agent(1), Some(AgentId::MAIN), "a");
    add(&mut scene, agent(2), Some(AgentId::MAIN), "b");
    add(&mut scene, agent(3), Some(agent(1)), "c");
    scene
}

fn ids(scene: &Scene) -> Vec<Item> {
    roster(scene).into_iter().map(|(item, _)| item).collect()
}

#[test]
fn the_roster_is_in_tree_order_with_depths() {
    let rows = agents(&scene());
    assert_eq!(
        rows,
        [
            (AgentId::MAIN, 0),
            (agent(1), 1),
            (agent(3), 2),
            (agent(2), 1)
        ]
    );
}

#[test]
fn no_rows_while_the_root_works_alone_or_after_its_turn() {
    let mut alone = Scene::default();
    alone.apply(&View::AgentAdded {
        agent: AgentId::MAIN,
        parent: None,
        name: "main".into(),
    });
    assert!(roster(&alone).is_empty());
    let mut done = scene();
    done.apply(&View::TurnEnded {
        agent: AgentId::MAIN,
        how: Ended::Settled,
    });
    assert!(roster(&done).is_empty());
}

#[test]
fn a_finished_child_keeps_its_row_until_the_root_ends() {
    let mut scene = scene();
    scene.apply(&View::TurnEnded {
        agent: agent(2),
        how: Ended::Settled,
    });
    assert!(ids(&scene).contains(&id(2)));
}

#[test]
fn down_enters_on_the_first_child_and_esc_leaves() {
    let roster = ids(&scene());
    let mut picker = Picker::default();
    assert_eq!(picker.key(Key::Down, &roster), None);
    assert_eq!((picker.mode, picker.focus), (Mode::List, Some(id(1))));
    picker.key(Key::Down, &roster);
    assert_eq!(picker.focus, Some(id(3)));
    picker.key(Key::Enter, &roster);
    assert_eq!(picker.mode, Mode::Open);
    picker.key(Key::Tab, &roster);
    assert_eq!(picker.focus, Some(id(2)));
    picker.key(Key::Esc, &roster);
    assert_eq!(picker, Picker::default());
}

/// Ctrl+T opens the first child from the prompt, moves on among the
/// children (never to the root) and Esc comes back to the prompt.
#[test]
fn jump_opens_the_first_child_cycles_the_children_and_esc_returns() {
    let roster = ids(&scene());
    let mut picker = Picker::default();
    assert_eq!(picker.key(Key::Jump, &roster), None);
    assert_eq!((picker.mode, picker.focus), (Mode::Open, Some(id(1))));
    let mut seen = Vec::new();
    for _ in 0..roster.len() {
        picker.key(Key::Jump, &roster);
        seen.push(picker.focus);
    }
    assert!(!seen.contains(&roster.first().copied()), "{seen:?}");
    assert_eq!(picker.mode, Mode::Open);
    picker.key(Key::Esc, &roster);
    assert_eq!(picker, Picker::default());
    let mut listed = Picker::default();
    listed.key(Key::Down, &roster);
    listed.key(Key::Jump, &roster);
    assert_eq!((listed.mode, listed.focus), (Mode::Open, Some(id(1))));
}

/// Focus is an identity: a row added above the focus between keys does
/// not move the target of a stop.
#[test]
fn a_stop_hits_the_focused_agent_whatever_rows_appear() {
    let mut scene = scene();
    let mut picker = Picker::default();
    picker.key(Key::Down, &ids(&scene));
    picker.key(Key::Down, &ids(&scene));
    assert_eq!(picker.focus, Some(id(3)));
    scene.apply(&View::AgentAdded {
        agent: agent(4),
        parent: Some(agent(1)),
        name: "d".into(),
    });
    scene.apply(&View::AgentStatus {
        agent: agent(4),
        status: "working".into(),
    });
    assert_eq!(picker.key(Key::Stop, &ids(&scene)), None);
    assert_eq!(picker.confirm, Some(id(3)));
    assert_eq!(
        picker.key(Key::Yes, &ids(&scene)),
        Some(Action::Stop(agent(3)))
    );
}

/// Only a stop is an action: no other key, in any mode, reaches an agent.
#[test]
fn moving_opening_and_closing_return_no_action() {
    let roster = ids(&scene());
    let keys = [
        Key::Down,
        Key::Up,
        Key::Enter,
        Key::Tab,
        Key::Jump,
        Key::Esc,
    ];
    for first in keys {
        for second in keys {
            for third in keys {
                let mut picker = Picker::default();
                for key in [first, second, third] {
                    assert_eq!(picker.key(key, &roster), None);
                }
            }
        }
    }
}

#[test]
fn the_picker_closes_when_nothing_is_left_to_show() {
    let mut picker = Picker::default();
    picker.key(Key::Down, &ids(&scene()));
    assert!(picker.settle(&[]));
    assert_eq!(picker, Picker::default());
    assert!(!picker.settle(&[]));
}

/// `x` asks; only `y` stops; the target is the agent focused at `x`,
/// whatever the roster does between the two keys.
#[test]
fn only_y_after_x_stops_and_it_stops_the_agent_asked_about() {
    let full = ids(&scene());
    for later in [
        full.clone(),
        vec![id(0), id(1)],
        vec![id(0), id(2), id(1), id(3)],
        vec![id(0)],
    ] {
        let mut picker = Picker::default();
        picker.key(Key::Down, &full);
        picker.key(Key::Down, &full);
        assert_eq!(picker.focus, Some(id(3)));
        picker.key(Key::Stop, &full);
        let wanted = later.contains(&id(3)).then_some(Action::Stop(agent(3)));
        assert_eq!(picker.key(Key::Yes, &later), wanted, "{later:?}");
        assert_eq!(picker.confirm, None);
    }
    for other in [
        Key::Up,
        Key::Down,
        Key::Enter,
        Key::Esc,
        Key::Tab,
        Key::Stop,
        Key::Other,
        Key::Click(id(1)),
    ] {
        let mut picker = Picker::default();
        picker.key(Key::Down, &full);
        picker.key(Key::Stop, &full);
        let before = (picker.mode, picker.focus);
        assert_eq!(picker.key(other, &full), None, "{other:?}");
        assert_eq!(
            (picker.mode, picker.focus, picker.confirm),
            (before.0, before.1, None)
        );
    }
}

#[test]
fn a_press_focuses_then_opens_and_a_press_on_the_root_returns() {
    let roster = ids(&scene());
    let mut picker = Picker::default();
    picker.key(Key::Click(id(2)), &roster);
    assert_eq!((picker.mode, picker.focus), (Mode::List, Some(id(2))));
    picker.key(Key::Click(id(2)), &roster);
    assert_eq!(picker.mode, Mode::Open);
    picker.key(Key::Click(id(3)), &roster);
    assert_eq!((picker.mode, picker.focus), (Mode::Open, Some(id(3))));
    picker.key(Key::Click(id(0)), &roster);
    assert_eq!(picker, Picker::default());
    picker.key(Key::Click(id(9)), &roster);
    assert_eq!(picker, Picker::default());
}

/// `m` fixes who the line is for; only Enter sends it, to that agent, or to
/// no one if it has left; Esc drops it; nothing else moves anything.
#[test]
fn mail_is_for_the_agent_focused_at_m_and_only_enter_sends_it() {
    let full = ids(&scene());
    for later in [full.clone(), vec![id(0), id(1)], vec![id(0)]] {
        let mut picker = Picker::default();
        picker.key(Key::Down, &full);
        picker.key(Key::Down, &full);
        assert_eq!(picker.focus, Some(id(3)));
        assert_eq!(picker.key(Key::Mail, &full), None);
        assert_eq!(picker.mailing, Some(agent(3)));
        for noise in [
            Key::Up,
            Key::Down,
            Key::Tab,
            Key::Enter,
            Key::Stop,
            Key::Yes,
        ] {
            assert_eq!(picker.key(noise, &later), None);
            assert_eq!(picker.mailing, Some(agent(3)), "{noise:?}");
        }
        let wanted = later.contains(&id(3)).then_some(Action::Mail(agent(3)));
        assert_eq!(picker.key(Key::Send, &later), wanted);
        assert_eq!(picker.mailing, None);
    }
    let mut picker = Picker::default();
    picker.key(Key::Down, &full);
    picker.key(Key::Mail, &full);
    assert_eq!(picker.key(Key::Cancel, &full), None);
    assert_eq!((picker.mailing, picker.mode), (None, Mode::List));
}

#[test]
fn the_root_is_never_mailed() {
    let roster = ids(&scene());
    let mut picker = Picker::default();
    picker.key(Key::Down, &roster);
    picker.key(Key::Up, &roster);
    assert_eq!(picker.focus, Some(id(0)));
    picker.key(Key::Mail, &roster);
    assert_eq!(picker.mailing, None);
}
