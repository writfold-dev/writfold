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

fn scene(unwoken: Option<u32>) -> Scene {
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
    let scene = scene(None);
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
        unwoken: None,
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
fn a_task_is_opened_and_stopped_by_identity() {
    let scene = scene(None);
    let rows: Vec<Item> = roster(&scene).into_iter().map(|(item, _)| item).collect();
    let mut picker = Picker::default();
    assert_eq!(picker.key(Key::Down, &rows), None);
    assert_eq!(picker.focus, Some(Item::Task(1)));
    picker.key(Key::Down, &rows);
    picker.key(Key::Enter, &rows);
    assert_eq!(
        (picker.mode, picker.focus),
        (Mode::Open, Some(Item::Task(2)))
    );
    picker.key(Key::Tab, &rows);
    assert_eq!(picker.focus, Some(Item::Task(3)));
    picker.key(Key::Tab, &rows);
    assert_eq!(picker.focus, Some(Item::Task(1)));
    picker.key(Key::Esc, &rows);
    picker.key(Key::Down, &rows);
    picker.key(Key::Down, &rows);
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
        (Mode::Open, Some(Item::Task(3)))
    );
    picker.key(Key::Stop, &fewer);
    assert_eq!(picker.key(Key::Other, &fewer), None);
}

#[test]
fn the_spent_wakes_are_said_and_the_operators_prompt_clears_the_ends() {
    let mut scene = scene(Some(3));
    let said = drawn(&scene, 60, None).join("\n");
    assert!(said.contains("    Writfold has woken 3 times\n"), "{said}");
    assert!(
        said.contains("it tells the model with your next prompt"),
        "{said}"
    );
    let wide = drawn(&scene, 80, None).join("\n");
    let row = "Writfold has woken 3 times · it tells the model with your next prompt";
    assert!(wide.contains(row), "{wide}");
    scene.apply(&View::Prompt {
        agent: AgentId::MAIN,
        text: "go on".into(),
        places: Vec::new(),
    });
    let after = drawn(&scene, 60, None).join("\n");
    assert!(
        !after.contains("task 3") && !after.contains("woken"),
        "{after}"
    );
    assert_eq!(scene.running_tasks(), 2);
}

/// At a width where one row has no room for the whole right end, none says
/// more than it.
#[test]
fn every_row_of_a_width_says_the_same_of_its_task() {
    let mut scene = Scene::default();
    let mut long = task(2, "cargo watch -x test", Some((false, "exit 101")));
    long.age_s = 3_900;
    scene.apply(&View::Tasks {
        rows: vec![task(1, "npm run dev -- --port 4010", None), long],
        unwoken: None,
    });
    for width in [60, 80, 100] {
        let rows = drawn(&scene, width, None);
        let counted = |row: &&String| row.contains("· 214");
        let worded = |row: &&String| row.contains("214 lines");
        let heads: Vec<&String> = rows.iter().filter(|row| row.contains("task ")).collect();
        let counts = heads.iter().filter(|row| counted(row)).count();
        let words = heads.iter().filter(|row| worded(row)).count();
        assert!(counts == 0 || counts == 2, "{width}: {rows:?}");
        assert!(words == 0 || words == 2, "{width}: {rows:?}");
    }
}

/// Red and its cross are for a failure: an exit 0 and a stop are neither.
#[test]
fn an_end_that_is_no_failure_is_neutral() {
    let mut scene = Scene::default();
    scene.apply(&View::Tasks {
        rows: vec![
            task(1, "true", Some((true, "exit 0"))),
            task(2, "sleep 9", Some((true, "stopped by you"))),
            task(3, "false", Some((false, "exit 1"))),
        ],
        unwoken: None,
    });
    let rows = drawn(&scene, 80, None);
    let marks: Vec<char> = (rows.iter())
        .filter(|row| row.contains("task "))
        .filter_map(|row| row.trim_start().chars().next())
        .collect();
    assert_eq!(marks, ['●', '●', '✗']);
}

/// What a task wrote is shown whole, with nothing in it left to act.
#[test]
fn an_opened_task_shows_its_output_harmless() {
    let text = "\x1b]0;title\x07one\x1b[2J\n\u{9b}31m\u{202e}two\r\n\x1b]52;c;aGk=\x1b\\\x08\x07\n\
                a line that is far longer than the forty cells this terminal has to show it in\n";
    let rows = crate::openview::task_output("echo \x1b[2J", text, room(40));
    let shown: Vec<&str> = rows.iter().map(|line| line.text.as_str()).collect();
    for row in &shown {
        let acts = |c: char| c.is_control() || ('\u{202a}'..='\u{202e}').contains(&c);
        assert!(!row.chars().any(acts), "{row:?}");
        assert!(row.chars().count() <= 40, "{row:?}");
    }
    let all = shown.join("");
    assert!(all.contains("one") && all.contains("two"), "{all}");
    assert!(all.contains("to show it in"), "{all}");
    let none = crate::openview::task_output("true", "", room(40));
    assert!(none.iter().any(|line| line.text == "no output yet"));
}

/// However long the command, the hint of what `y` does stays on the row.
#[test]
fn the_question_leaves_room_for_what_answers_it() {
    let scene = scene(None);
    let hints = crate::status::hints(crate::status::Held::ConfirmTask(2));
    for width in [60, 80, 100] {
        let asked = crate::openview::asked_of(&scene, Item::Task(2), room(width));
        let row = crate::status::doing(&asked.unwrap_or_default(), false, &hints, room(width));
        assert!(
            row.text.contains("stop task 2?") && row.text.ends_with("esc keeps it"),
            "{width}: {:?}",
            row.text
        );
    }
}

/// A narrow row under an opened task keeps the way back, and an ended task
/// is offered no stop.
#[test]
fn the_output_keeps_the_way_back_and_offers_no_stop_of_what_ended() {
    let words = "task 3 · rows 1–11 of 11, following";
    let row = |running, width| {
        let hints = crate::status::hints(crate::status::Held::Output { running });
        crate::status::doing(words, false, &hints, room(width)).text
    };
    for width in [60, 80, 100] {
        assert!(row(true, width).contains("esc back"), "{width}");
        assert!(!row(false, width).contains("x stop"), "{width}");
    }
    assert!(!row(true, 80).contains("tab next task"));
    assert!(row(true, 100).contains("x stop · tab next task"));
}

/// In the list too, only a task that runs is offered a stop.
#[test]
fn an_ended_row_is_offered_no_stop() {
    let row = |running| {
        let hints = crate::status::hints(crate::status::Held::Task { running });
        crate::status::doing("idle", false, &hints, room(80)).text
    };
    assert!(row(true).contains("enter open · x stop · esc back"));
    assert!(row(false).contains("enter open · esc back"));
    assert!(!row(false).contains("x stop"));
}
