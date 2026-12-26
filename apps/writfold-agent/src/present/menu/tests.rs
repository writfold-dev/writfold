use super::*;
use crate::edge::Input;
use crate::theme::cells;
use writfold_harness_view::status::{Fields, Held};

/// Opening, moving in, filling from and closing the list, and typing in
/// it, ask nothing of the loop, so no event reaches the engine: every
/// sequence of up to four such inputs.
#[test]
fn a_list_that_runs_nothing_reaches_nothing() -> io::Result<()> {
    let typed = |text: &str| Input::Draft {
        text: text.to_owned(),
        cursor: text.len(),
        pastes: Default::default(),
    };
    let inputs = [
        typed("/"),
        typed("/lo"),
        typed(""),
        Input::Menu(slash::Key::List(list::Key::Down)),
        Input::Menu(slash::Key::List(list::Key::PageDown)),
        Input::Menu(slash::Key::List(list::Key::Up)),
        typed("/effort "),
        Input::Menu(slash::Key::Lower),
        Input::Menu(slash::Key::Higher),
        Input::Menu(slash::Key::Tab),
        Input::Menu(slash::Key::Esc),
    ];
    let size = Size {
        width: 80,
        height: 24,
    };
    let (scene, count) = (Scene::default(), inputs.len());
    for tape in 0..count.pow(4) {
        let mut present = Present::new(Fields::default(), cells);
        let mut screen = Inline::new(Vec::new());
        let mut rest = tape;
        for _ in 0..4 {
            let step = present.input(inputs[rest % count].clone(), &mut screen, &scene, size)?;
            assert_eq!(step, Step::Continue, "tape {tape}");
            rest /= count;
        }
    }
    Ok(())
}

#[test]
fn help_opens_the_pager_at_its_top_and_a_path_is_a_prompt() -> io::Result<()> {
    let size = Size {
        width: 80,
        height: 12,
    };
    let (scene, mut screen) = (Scene::default(), Inline::new(Vec::new()));
    let mut present = Present::new(Fields::default(), cells);
    let help = Input::Submit("/help".into());
    assert_eq!(
        present.input(help, &mut screen, &scene, size)?,
        Step::Continue
    );
    assert!(present.paging() && present.shared.take_paged());
    present.paint(0, &mut screen, &scene, size)?;
    present.input(Input::Page(Page::Close), &mut screen, &scene, size)?;
    assert!(!present.paging());
    let path = "/home/u/x.rs fails to build";
    assert_eq!(
        present.run_line(path.into(), &scene),
        Step::Submit(path.into())
    );
    assert_eq!(present.run_line("/quit".into(), &scene), Step::Quit);
    assert_eq!(present.run_line("/nope".into(), &scene), Step::Continue);
    let painted = String::from_utf8_lossy(&screen.finish()?).into_owned();
    assert!(painted.contains("Commands") && painted.contains("rows 1–11 of"));
    Ok(())
}

/// `/model` opens the models with the slider of the one in focus: ← → move
/// its cursor and Enter asks for both. A model typed whole is asked for as
/// it is, listed or not.
#[test]
fn a_model_and_its_effort_are_chosen_on_one_screen_or_typed() -> io::Result<()> {
    let size = Size {
        width: 80,
        height: 40,
    };
    let (scene, mut screen) = (Scene::default(), Inline::new(Vec::new()));
    let mut present = Present::new(Fields::default(), cells);
    present.models.used.id = "gpt-6-luna".into();
    let empty = || Input::Draft {
        text: String::new(),
        cursor: 0,
        pastes: Default::default(),
    };
    let mut press = |present: &mut Present, key| -> io::Result<Step> {
        let step = present.input(Input::Menu(key), &mut screen, &scene, size)?;
        if key == slash::Key::List(list::Key::Enter) {
            present.input(empty(), &mut screen, &scene, size)?;
        }
        Ok(step)
    };
    let enter = slash::Key::List(list::Key::Enter);
    present.surface.load("/model");
    assert_eq!(press(&mut present, enter)?, Step::Continue);
    assert!(present.choosing_model());
    press(&mut present, slash::Key::Higher)?;
    assert_eq!(present.surface.typed(), "/model ");
    assert_eq!(
        press(&mut present, enter)?,
        chosen("gpt-6-luna", Some("none"))
    );
    assert_eq!(
        present.surface.typed(),
        "",
        "the prompt is empty after a choice"
    );
    for (line, want) in [
        ("/model not-listed", chosen("not-listed", None)),
        ("/model not-listed high", chosen("not-listed", Some("high"))),
    ] {
        present.surface.load(line);
        assert_eq!(press(&mut present, enter)?, want, "{line}");
    }
    Ok(())
}

fn chosen(id: &str, effort: Option<&str>) -> Step {
    Step::Slash(slash::Command::Model(
        ModelChoice {
            id: id.into(),
            effort: effort.map(str::to_owned),
        },
        false,
    ))
}

/// `/effort WORD`, `/thinking WORD` and `/model ID WORD` ask for one thing;
/// the model in use keeps its effort where none is named, and a choice that
/// changes nothing asks for nothing.
#[test]
fn a_typed_effort_is_a_choice_of_the_model_in_use() {
    let scene = Scene::default();
    let mut present = Present::new(Fields::default(), cells);
    present.models.used = ModelChoice {
        id: "gpt-6-luna".into(),
        effort: Some("high".into()),
    };
    for line in [
        "/effort low",
        "/thinking low",
        "/model gpt-6-luna low",
        "/effort low --force",
    ] {
        present.chosen.clear();
        let step = present.run_line(line.into(), &scene);
        let force = line.ends_with("--force");
        assert!(
            matches!(&step, Step::Slash(slash::Command::Model(c, f))
                if c.id == "gpt-6-luna" && c.effort.as_deref() == Some("low") && *f == force),
            "{line}: {step:?}"
        );
    }
    present.chosen.clear();
    assert_eq!(
        present.run_line("/effort default".into(), &scene),
        chosen("gpt-6-luna", None)
    );
    present.chosen.clear();
    assert_eq!(
        present.run_line("/model gpt-6-luna default".into(), &scene),
        chosen("gpt-6-luna", None)
    );
    for line in [
        "/effort high",
        "/model gpt-6-luna",
        "/model gpt-6-luna high",
    ] {
        present.note = None;
        present.chosen.clear();
        assert_eq!(present.run_line(line.into(), &scene), Step::Continue);
        assert_eq!(
            present.note.as_deref(),
            Some("gpt-6-luna is already at effort high\n"),
            "{line}"
        );
    }
    present.models.used.effort = None;
    present.chosen.clear();
    assert_eq!(
        present.run_line("/effort default".into(), &scene),
        Step::Continue
    );
    assert_eq!(
        present.note.as_deref(),
        Some("gpt-6-luna is already at the default effort\n")
    );
}

/// The slider takes the list's place, with the keys of its own state: the
/// track from 23 rows, the words on 22.
#[test]
fn the_slider_is_drawn_by_the_terminals_height() {
    let scene = Scene::default();
    let mut present = Present::new(Fields::default(), cells);
    present.models.used.id = "gpt-6.3-astra".into();
    present.surface.load("/effort ");
    let room = Room {
        draw: writfold_harness_view::markdown::Draw::Full,
        width: 80,
        measure: cells,
    };
    assert_eq!(present.menu_rows(&scene, room, (23, 0)).len(), 9);
    assert_eq!(present.menu_rows(&scene, room, (22, 0)).len(), 4);
    assert_eq!(present.sliding(&scene), Some(Held::Slider { levels: true }));
    present.models.used.id = "a-third-model".into();
    assert_eq!(present.menu_rows(&scene, room, (42, 0)).len(), 2);
    assert_eq!(
        present.sliding(&scene),
        Some(Held::Slider { levels: false })
    );
}

/// Two choices before the session has said the first is in use (a session
/// still starting): the second is compared with the first, so going back is
/// a change and repeating it is none.
#[test]
fn a_second_quick_choice_is_compared_with_the_first() {
    let scene = Scene::default();
    let mut present = Present::new(Fields::default(), cells);
    present.models.used = ModelChoice {
        id: "gpt-6-luna".into(),
        effort: Some("medium".into()),
    };
    let first = present.run_line("/effort high".into(), &scene);
    assert_eq!(first, chosen("gpt-6-luna", Some("high")));
    assert_eq!(
        present.run_line("/effort high".into(), &scene),
        Step::Continue
    );
    let back = present.run_line("/effort medium".into(), &scene);
    assert_eq!(back, chosen("gpt-6-luna", Some("medium")));
}

/// On a screen too short to show the marked model and its effort, Enter and
/// the arrows change nothing and the list stays.
#[test]
fn enter_changes_nothing_on_a_screen_too_short_to_choose() -> io::Result<()> {
    let size = Size {
        width: 80,
        height: 7,
    };
    let (scene, mut screen) = (Scene::default(), Inline::new(Vec::new()));
    let mut present = Present::new(Fields::default(), cells);
    present.models.used.id = "gpt-6-luna".into();
    present.models.all = vec![
        crate::providers::models::known("gpt-6-luna"),
        crate::providers::models::known("gpt-6.3-astra"),
    ];
    present.surface.load("/model ");
    let down = slash::Key::List(list::Key::Down);
    present.input(Input::Menu(down), &mut screen, &scene, size)?;
    let marked = |present: &Present| present.menu_rows(&scene, present.room(size), (40, 0));
    let before = marked(&present);
    let room = present.room(size);
    let rows = present.menu_rows(&scene, room, (size.height, 0));
    assert!(
        rows.len() == 1 && rows[0].text.contains("too short"),
        "{rows:?}"
    );
    for key in [slash::Key::Higher, slash::Key::List(list::Key::Enter)] {
        let step = present.input(Input::Menu(key), &mut screen, &scene, size)?;
        assert_eq!(step, Step::Continue);
    }
    let cleared = Input::Draft {
        text: String::new(),
        cursor: 0,
        pastes: Default::default(),
    };
    present.input(cleared, &mut screen, &scene, size)?;
    assert_eq!(present.surface.typed(), "/model ");
    assert_eq!(marked(&present), before, "the marked model and level stay");
    Ok(())
}
