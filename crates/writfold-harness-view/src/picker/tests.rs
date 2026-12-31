use super::*;
use writfold_harness::{
    event::{TaskView, View},
    turn::Ended,
};

fn id(n: u32) -> AgentId {
    AgentId(n)
}

fn ag(n: u32) -> Item {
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
    add(&mut scene, id(1), Some(AgentId::MAIN), "a");
    add(&mut scene, id(2), Some(AgentId::MAIN), "b");
    add(&mut scene, id(3), Some(id(1)), "c");
    scene
}

fn ids(scene: &Scene) -> Vec<Item> {
    items(scene)
}

#[test]
fn the_roster_is_in_tree_order_with_depths() {
    let rows = roster(&scene());
    assert_eq!(
        rows,
        [(AgentId::MAIN, 0), (id(1), 1), (id(3), 2), (id(2), 1)]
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
fn ended_children_leave_the_live_fleet_immediately() {
    for how in [
        Ended::Settled,
        Ended::Unsettled,
        Ended::Declined,
        Ended::Held,
        Ended::Interrupted,
    ] {
        let mut s = scene();
        s.apply(&View::TurnEnded { agent: id(2), how });
        assert!(!ids(&s).contains(&ag(2)), "{how:?}");
        assert!(ids(&s).contains(&ag(1)), "{how:?}");
        // Full history stays on `scene.agents` for `/agents` and opened views.
        assert!(s.agents.iter().any(|row| row.agent == id(2)), "{how:?}");
    }
    // A still-live grandchild stays visible if its parent ends first.
    let mut s = scene();
    s.apply(&View::TurnEnded {
        agent: id(1),
        how: Ended::Interrupted,
    });
    assert_eq!(roster(&s), [(AgentId::MAIN, 0), (id(3), 1), (id(2), 1)]);
    // Once every child has ended, the live fleet strip collapses to empty.
    s.apply(&View::TurnEnded {
        agent: id(3),
        how: Ended::Settled,
    });
    s.apply(&View::TurnEnded {
        agent: id(2),
        how: Ended::Settled,
    });
    assert!(roster(&s).is_empty());
}

#[test]
fn settle_moves_focus_and_clears_pending_actions_when_a_focused_child_retires() {
    let mut s = scene();
    let mut picker = Picker::default();
    picker.key(Key::Click(ag(2)), &ids(&s));
    picker.key(Key::Stop, &ids(&s));
    assert_eq!(picker.confirm, Some(ag(2)));
    s.apply(&View::TurnEnded {
        agent: id(2),
        how: Ended::Settled,
    });
    assert!(!picker.settle(&ids(&s)));
    assert_eq!(picker.mode, Mode::List);
    assert_eq!(picker.focus, Some(ag(1)));
    assert_eq!(picker.confirm, None);

    picker.key(Key::Mail, &ids(&s));
    assert_eq!(picker.mailing, Some(id(1)));
    s.apply(&View::TurnEnded {
        agent: id(1),
        how: Ended::Interrupted,
    });
    assert!(!picker.settle(&ids(&s)));
    assert_eq!(picker.focus, Some(ag(3)));
    assert_eq!(picker.mailing, None);
}

#[test]
fn down_enters_on_the_first_child_and_esc_leaves() {
    let roster = ids(&scene());
    let mut picker = Picker::default();
    assert_eq!(picker.key(Key::Down, &roster), None);
    assert_eq!((picker.mode, picker.focus), (Mode::List, Some(ag(1))));
    picker.key(Key::Down, &roster);
    assert_eq!(picker.focus, Some(ag(3)));
    picker.key(Key::Enter, &roster);
    assert_eq!(picker.mode, Mode::Open);
    picker.key(Key::Tab, &roster);
    assert_eq!(picker.focus, Some(ag(2)));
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
    assert_eq!((picker.mode, picker.focus), (Mode::Open, Some(ag(1))));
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
    assert_eq!((listed.mode, listed.focus), (Mode::Open, Some(ag(1))));
}

/// Focus is an identity: a row added above the focus between keys does
/// not move the target of a stop.
#[test]
fn a_stop_hits_the_focused_agent_whatever_rows_appear() {
    let mut scene = scene();
    let mut picker = Picker::default();
    picker.key(Key::Down, &ids(&scene));
    picker.key(Key::Down, &ids(&scene));
    assert_eq!(picker.focus, Some(ag(3)));
    scene.apply(&View::AgentAdded {
        agent: id(4),
        parent: Some(id(1)),
        name: "d".into(),
    });
    scene.apply(&View::AgentStatus {
        agent: id(4),
        status: "working".into(),
    });
    assert_eq!(picker.key(Key::Stop, &ids(&scene)), None);
    assert_eq!(picker.confirm, Some(ag(3)));
    assert_eq!(
        picker.key(Key::Yes, &ids(&scene)),
        Some(Action::Stop(id(3)))
    );
}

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

#[test]
fn only_y_after_x_stops_and_it_stops_the_agent_asked_about() {
    let full = ids(&scene());
    for later in [
        full.clone(),
        vec![ag(0), ag(1)],
        vec![ag(0), ag(2), ag(1), ag(3)],
        vec![ag(0)],
    ] {
        let mut picker = Picker::default();
        picker.key(Key::Down, &full);
        picker.key(Key::Down, &full);
        assert_eq!(picker.focus, Some(ag(3)));
        picker.key(Key::Stop, &full);
        let wanted = later.contains(&ag(3)).then_some(Action::Stop(id(3)));
        assert_eq!(picker.key(Key::Yes, &later), wanted, "{later:?}");
        assert_eq!(picker.confirm, None);
    }
    for keep in [Key::Esc, Key::Other] {
        let mut picker = Picker::default();
        picker.key(Key::Down, &full);
        picker.key(Key::Stop, &full);
        let before = (picker.mode, picker.focus);
        assert_eq!(picker.key(keep, &full), None, "{keep:?}");
        assert_eq!(
            (picker.mode, picker.focus, picker.confirm),
            (before.0, before.1, None)
        );
    }
    // Arrows in the list close the question AND move focus (#921).
    let mut picker = Picker::default();
    picker.key(Key::Down, &full);
    assert_eq!(picker.focus, Some(ag(1)));
    picker.key(Key::Stop, &full);
    assert_eq!(picker.confirm, Some(ag(1)));
    assert_eq!(picker.key(Key::Down, &full), None);
    assert_eq!(picker.confirm, None);
    assert_eq!(picker.focus, Some(ag(3)));
    picker.key(Key::Stop, &full);
    assert_eq!(picker.key(Key::Up, &full), None);
    assert_eq!(picker.confirm, None);
    assert_eq!(picker.focus, Some(ag(1)));
    // Non-confirm/non-arrow keys do not eat the question.
    for ignored in [Key::Enter, Key::Tab, Key::Stop, Key::Click(ag(1))] {
        let mut picker = Picker::default();
        picker.key(Key::Down, &full);
        picker.key(Key::Stop, &full);
        assert_eq!(picker.key(ignored, &full), None, "{ignored:?}");
        assert_eq!(picker.confirm, Some(ag(1)), "{ignored:?}");
    }
}

#[test]
fn a_press_focuses_then_opens_and_a_press_on_the_root_returns() {
    let roster = ids(&scene());
    let mut picker = Picker::default();
    picker.key(Key::Click(ag(2)), &roster);
    assert_eq!((picker.mode, picker.focus), (Mode::List, Some(ag(2))));
    picker.key(Key::Click(ag(2)), &roster);
    assert_eq!(picker.mode, Mode::Open);
    picker.key(Key::Click(ag(3)), &roster);
    assert_eq!((picker.mode, picker.focus), (Mode::Open, Some(ag(3))));
    picker.key(Key::Click(Item::Agent(AgentId::MAIN)), &roster);
    assert_eq!(picker, Picker::default());
    picker.key(Key::Click(ag(9)), &roster);
    assert_eq!(picker, Picker::default());
}

#[test]
fn mail_is_for_the_agent_focused_at_m_and_only_enter_sends_it() {
    let full = ids(&scene());
    for later in [full.clone(), vec![ag(0), ag(1)], vec![ag(0)]] {
        let mut picker = Picker::default();
        picker.key(Key::Down, &full);
        picker.key(Key::Down, &full);
        assert_eq!(picker.focus, Some(ag(3)));
        assert_eq!(picker.key(Key::Mail, &full), None);
        assert_eq!(picker.mailing, Some(id(3)));
        for noise in [
            Key::Up,
            Key::Down,
            Key::Tab,
            Key::Enter,
            Key::Stop,
            Key::Yes,
        ] {
            assert_eq!(picker.key(noise, &later), None);
            assert_eq!(picker.mailing, Some(id(3)), "{noise:?}");
        }
        let wanted = later.contains(&ag(3)).then_some(Action::Mail(id(3)));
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
    assert_eq!(picker.focus, Some(ag(0)));
    picker.key(Key::Mail, &roster);
    assert_eq!(picker.mailing, None);
}

/// Property test over mixed agent & task rosters (#950): focus is an identity,
/// `m` does nothing on a task, `x` then `y` stops the exact task focused at `x`
/// (or nothing if it left), and no key other than `y` after `x` stops anything.
#[test]
fn tasks_share_the_picker_by_identity_and_ignore_mail() {
    let mut s = scene();
    for tid in [1_u64, 2] {
        s.apply(&View::Task(TaskView::Started {
            id: tid,
            owner: AgentId::MAIN,
            command: format!("cmd-{tid}"),
            why: String::new(),
            marked: tid == 1,
            started_ms: 0,
        }));
    }
    let mixed = items(&s);
    assert_eq!(
        mixed,
        [ag(0), ag(1), ag(3), ag(2), Item::Task(1), Item::Task(2)]
    );
    let mut picker = Picker::default();
    picker.key(Key::Click(Item::Task(1)), &mixed);
    assert_eq!(
        (picker.mode, picker.focus),
        (Mode::List, Some(Item::Task(1)))
    );
    // `m` is a no-op on a task.
    assert_eq!(picker.key(Key::Mail, &mixed), None);
    assert_eq!(picker.mailing, None);
    // `x` fixes Task(1) by identity even if rows reorder or vanish before `y`.
    assert_eq!(picker.key(Key::Stop, &mixed), None);
    assert_eq!(picker.confirm, Some(Item::Task(1)));
    let reordered = vec![Item::Task(2), ag(0), Item::Task(1)];
    assert_eq!(picker.key(Key::Yes, &reordered), Some(Action::StopTask(1)));
    // Tasks-only roster at idle: `↓` focuses Task(1) immediately.
    let only_tasks = vec![Item::Task(1), Item::Task(2)];
    let mut p2 = Picker::default();
    assert_eq!(p2.key(Key::Down, &only_tasks), None);
    assert_eq!(p2.focus, Some(Item::Task(1)));
    assert_eq!(p2.key(Key::Stop, &only_tasks), None);
    assert_eq!(p2.key(Key::Other, &only_tasks), None);
    assert_eq!(p2.key(Key::Stop, &only_tasks), None);
    assert_eq!(p2.key(Key::Yes, &[Item::Task(2)]), None);
}

mod identity;
