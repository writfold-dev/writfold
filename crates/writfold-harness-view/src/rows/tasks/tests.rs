//! The task rows: what they say at each width, what never reaches the
//! terminal, and what the list's keys do on them (#989, #950).
use super::*;
use crate::{
    layout::Room,
    markdown::Draw,
    picker::{Action, Key, Mode, Picker, roster},
    rows::agent_rows,
};
use writfold_harness::{event::View, id::AgentId};

fn room(width: usize) -> Room {
    Room {
        draw: Draw::Full,
        width,
        measure: |_| 1,
    }
}

fn task(id: u64, command: &str, ended: Option<(bool, &str)>) -> TaskLine {
    TaskLine {
        id,
        command: command.into(),
        ended: ended.map(|(ok, how)| (ok, how.to_owned())),
        age_s: 240,
        lines: 214,
        last: "\x1b[32m  Local:\x1b[0m http://localhost:4010/".into(),
    }
}

fn scene(unwoken: bool) -> Scene {
    let mut scene = Scene::default();
    scene.apply(&View::Tasks {
        rows: vec![
            task(1, "npm run dev -- --port 4010", None),
            task(2, "cargo watch -x \"test -p harbor\"", None),
            task(3, "cargo bench --bench resolve", Some((false, "exit 101"))),
        ],
        unwoken,
    });
    scene
}

fn drawn(scene: &Scene, width: usize, focus: Option<Item>) -> Vec<String> {
    (agent_rows(scene, room(width), focus).into_iter())
        .map(|line| line.text)
        .collect()
}

#[test]
fn a_row_says_its_state_in_words_at_every_width() {
    let scene = scene(false);
    for width in [60, 80, 100] {
        let rows = drawn(&scene, width, None);
        assert_eq!(rows.len(), 6, "{width}: {rows:?}");
        let all = rows.join("\n");
        assert!(
            all.contains("task 1") && all.contains("running 4m"),
            "{all}"
        );
        assert!(all.contains("exit 101 · cargo"), "{width}: {all}");
        assert!(all.contains("ran 4m"), "{width}: {all}");
        assert!(all.contains("Local: http://localhost:4010/"), "{all}");
        for row in &rows {
            assert!(row.chars().count() <= width, "{width}: {row:?}");
        }
    }
}

#[test]
fn nothing_a_task_wrote_or_was_named_acts_on_the_terminal() {
    let nasty = "a\x1b]0;title\x07b\x1b[2Jc\x08\u{9b}31m\u{202e}d\re\x1bP+q\x1b\\f";
    let mut scene = Scene::default();
    let mut one = task(1, "echo \x1b[2J\x07\u{202e}x", None);
    one.last = nasty.into();
    scene.apply(&View::Tasks {
        rows: vec![one],
        unwoken: false,
    });
    for width in [60, 100] {
        for row in drawn(&scene, width, Some(Item::Task(1))) {
            let acts = |c: char| c.is_control() || ('\u{202a}'..='\u{202e}').contains(&c);
            assert!(!row.chars().any(acts), "{row:?}");
        }
    }
    assert_eq!(plain("one\rtwo"), "two");
    assert_eq!(plain("\x1b[1;31mred\x1b[0m\t."), "red .");
}

#[test]
fn a_task_is_stopped_by_identity_and_opens_nothing() {
    let scene = scene(false);
    let rows: Vec<Item> = roster(&scene).into_iter().map(|(item, _)| item).collect();
    let mut picker = Picker::default();
    assert_eq!(picker.key(Key::Down, &rows), None);
    assert_eq!(picker.focus, Some(Item::Task(1)));
    picker.key(Key::Down, &rows);
    picker.key(Key::Enter, &rows);
    assert_eq!(picker.mode, Mode::List);
    picker.key(Key::Stop, &rows);
    // The rows move under the question: the target does not.
    let fewer = [Item::Task(2), Item::Task(3)];
    assert_eq!(picker.key(Key::Yes, &fewer), Some(Action::StopTask(2)));
    picker.key(Key::Mail, &fewer);
    assert_eq!(picker.mailing, None);
    picker.key(Key::Click(Item::Task(3)), &fewer);
    picker.key(Key::Click(Item::Task(3)), &fewer);
    assert_eq!(
        (picker.mode, picker.focus),
        (Mode::List, Some(Item::Task(3)))
    );
    picker.key(Key::Stop, &fewer);
    assert_eq!(picker.key(Key::Other, &fewer), None);
}

#[test]
fn the_spent_wakes_are_said_and_the_operators_prompt_clears_the_ends() {
    let mut scene = scene(true);
    let said = drawn(&scene, 60, None).join("\n");
    assert!(
        said.contains("the note waits for your next prompt"),
        "{said}"
    );
    scene.apply(&View::Prompt {
        agent: AgentId::MAIN,
        text: "go on".into(),
        places: Vec::new(),
    });
    let after = drawn(&scene, 60, None).join("\n");
    assert!(
        !after.contains("task 3") && !after.contains("waits"),
        "{after}"
    );
    assert_eq!(scene.running_tasks(), 2);
}
