//! The slider under the list of models: its height, what another model
//! does to it, and what a short terminal keeps.
use super::*;
use crate::cells::Draw;
use crate::{
    list,
    models::{Efforts, Known},
};
use writfold_harness::event::ModelChoice;

fn one(_: char) -> usize {
    1
}

/// The room of a terminal of `columns` (#1799: full width).
fn room(columns: usize) -> Room {
    Room {
        width: columns,
        measure: one,
        draw: Draw::Full,
    }
}

fn model(words: &'static [&'static str]) -> Known {
    Known {
        id: "gpt-6.3-astra".into(),
        window: None,
        efforts: Efforts::Takes(words),
        ..Known::default()
    }
}

fn listed_models(count: usize) -> Models {
    let named = |n: usize| {
        let words: &'static [&'static str] = match n {
            1 => &[],
            _ => &["low", "medium", "high"],
        };
        Known {
            id: format!("model-{n}"),
            ..model(words)
        }
    };
    Models {
        all: (0..count).map(named).collect(),
        used: ModelChoice {
            id: "model-0".into(),
            effort: Some("high".into()),
        },
        ..Models::default()
    }
}

/// The block under the list is as tall for a model without a slider, and the
/// form counts the whole list: with 3 models the track needs 29 rows, with
/// 12 it needs 35.
#[test]
fn the_slider_under_the_models_has_one_height_and_counts_the_list() {
    for (count, track_from) in [(3, 29), (12, 35)] {
        let models = listed_models(count);
        for (height, tall) in [(track_from - 1, 3), (track_from, 8)] {
            for line in ["/model model-0 ", "/model model-1"] {
                let at = opened(&levels(&models, line));
                let block = under(&models, line, at, room(100), height);
                assert_eq!(block.len(), tall, "{count} {height} {line}");
            }
        }
    }
}

/// The cursor under the list starts on the level in use, on `default` for a
/// model that is not in use, and starts again on another model.
#[test]
fn another_model_starts_its_slider_again() {
    use crate::slash::{Did, Key, Menu};
    let models = listed_models(3);
    let list = |typed: &str| crate::models::rows(&models, typed).map(|(_, rows)| rows);
    let (mut menu, rows) = (Menu::default(), list("/model ").unwrap_or_default());
    let at = |menu: &Menu| {
        let levels = menu.on(&rows).map(|line| levels(&models, line));
        let levels = levels.unwrap_or_default();
        let at = menu.level(&levels);
        at.and_then(|at| levels.get(at))
            .map(|row| row.label.clone())
    };
    let press = |menu: &mut Menu, key| {
        let levels = menu.on(&rows).map(|line| levels(&models, line));
        menu.model_key(key, "/model ", &rows, &levels.unwrap_or_default())
    };
    let down = Key::List(list::Key::Down);
    assert_eq!(at(&menu).as_deref(), Some("high"));
    press(&mut menu, Key::Lower);
    assert_eq!(at(&menu).as_deref(), Some("medium"));
    press(&mut menu, down);
    assert_eq!(at(&menu), None, "a model without a slider");
    assert_eq!(
        press(&mut menu, Key::List(list::Key::Enter)),
        Some(Did::Run("/model model-1".into()))
    );
    press(&mut menu, down);
    assert_eq!(at(&menu).as_deref(), Some("default"));
    assert_eq!(
        press(&mut menu, Key::List(list::Key::Enter)),
        Some(Did::Run("/model model-2 default".into()))
    );
    press(&mut menu, Key::Higher);
    assert_eq!(
        press(&mut menu, Key::List(list::Key::Enter)),
        Some(Did::Run("/model model-2 low".into()))
    );
}

/// The marked model and its effort are on the screen at every height, with
/// what is left out counted; where they cannot be, the screen says so.
#[test]
fn a_short_terminal_keeps_the_marked_model_and_its_effort() {
    use crate::slash::{Key, Menu};
    for count in [3, 12] {
        let models = listed_models(count);
        let (_, rows) = crate::models::rows(&models, "/model ").unwrap_or_default();
        for marked in [0, 1, count / 2, count - 1] {
            let mut menu = Menu::default();
            for _ in 0..marked {
                menu.model_key(Key::List(list::Key::Down), "/model ", &rows, &[]);
            }
            for taken in [0, 3] {
                for height in 1..=24 {
                    for said in [None, Some("said")] {
                        let at = format!("{count} {marked} {taken} {height} {said:?}");
                        let listed = ("models", rows.as_slice());
                        let screen = menu.screen(&models, listed, said, room(100), (height, taken));
                        let chrome = 4 + crate::status::rows(height);
                        let space = height.saturating_sub(taken + chrome);
                        assert_eq!(wrong(&screen, (count, marked), space), None, "{at}");
                    }
                }
            }
        }
    }
}

/// What `screen` lacks of what a terminal with `space` rows is owed.
fn wrong(
    screen: &crate::slash::Screen,
    (count, marked): (usize, usize),
    space: usize,
) -> Option<String> {
    let text: Vec<&str> = screen.lines.iter().map(|line| line.text.as_str()).collect();
    let shown = |found: bool, what: &str| (!found).then(|| format!("{what}: {text:?}"));
    if screen.short {
        let said = text.len() == 1 && text.first().is_some_and(|row| row.contains("too short"));
        return shown(space < 3 && said, "said to be too short");
    }
    let own = format!("❯ model-{marked} ");
    let effort = match marked {
        1 => "takes no effort",
        0 => "[high]",
        _ => "[default]",
    };
    let listed = (text.iter()).filter(|row| row.contains("model-") && row.contains("window"));
    let hidden: usize = (text.iter())
        .filter(|row| row.contains("type to filter"))
        .flat_map(|row| row.split(" · "))
        .filter_map(|part| {
            let mut words = part.trim_start_matches("  … ").split(' ');
            words.next().and_then(|word| word.parse::<usize>().ok())
        })
        .sum();
    shown(text.len() <= space, "too many rows")
        .or_else(|| {
            shown(
                text.iter().any(|row| row.starts_with(&own)),
                "no marked row",
            )
        })
        .or_else(|| shown(text.iter().any(|row| row.contains(effort)), "no effort"))
        .or_else(|| shown(listed.count() + hidden == count, "models not counted"))
}
