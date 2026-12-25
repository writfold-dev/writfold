use super::*;
use crate::{glyph, list, markdown::Draw, models::Efforts};

const SCALES: [&[&str]; 6] = [
    &["high"],
    &["low", "high"],
    &["low", "medium", "high"],
    &["low", "medium", "high", "xhigh", "max"],
    &["none", "low", "medium", "high", "xhigh", "max"],
    &["none", "minimal", "low", "medium", "high", "xhigh", "max"],
];

fn one(_: char) -> usize {
    1
}

fn mapped(letter: char) -> usize {
    glyph::mapped_cells(letter).unwrap_or(1)
}

/// The room of a terminal of `columns`: its last column is kept free.
fn room(columns: usize) -> Room {
    Room {
        width: columns - 1,
        measure: one,
        draw: Draw::Full,
    }
}

fn model(words: &'static [&'static str]) -> Known {
    Known {
        id: "gpt-6.3-astra".into(),
        window: None,
        efforts: Efforts::Takes(words),
    }
}

fn models(id: &str, words: &'static [&'static str], effort: Option<&str>) -> Models {
    Models {
        all: vec![model(words)],
        used: ModelChoice {
            id: id.into(),
            effort: effort.map(str::to_owned),
        },
        ..Models::default()
    }
}

fn used(effort: Option<&str>) -> ModelChoice {
    ModelChoice {
        id: "gpt-6.3-astra".into(),
        effort: effort.map(str::to_owned),
    }
}

/// The cells of `text` where `glyph` stands.
fn cells(line: &Line, glyph: char) -> Vec<usize> {
    let at = line.text.chars().enumerate();
    at.filter_map(|(at, one)| (one == glyph).then_some(at))
        .collect()
}

/// Every stop stands under the `▼` that the cursor puts over it, every name
/// is centred on its stop, and no row is wider than the terminal.
#[test]
fn every_stop_is_under_its_mark_and_every_name_is_centred() {
    for words in SCALES {
        for width in [60, 80, 119] {
            let all: Vec<&str> = std::iter::once(DEFAULT)
                .chain(words.iter().copied())
                .collect();
            let mut stops = Vec::new();
            for (at, name) in all.iter().enumerate() {
                let lines = lines(
                    &model(words),
                    Some(&used(None)),
                    Some(at),
                    "",
                    Form::Track,
                    room(width),
                );
                assert_eq!(lines.len(), 8);
                let marker = cells(&lines[3], '▼');
                assert_eq!(marker.len(), 1, "{words:?} {width} {name}");
                let stop = marker[0];
                stops.push(stop);
                let under = lines[4].text.chars().nth(stop);
                assert!(matches!(under, Some('○' | '●')), "{words:?} {width} {name}");
                let start = stop - (name.len() - 1) / 2;
                let said: String = lines[5].text.chars().skip(start).take(name.len()).collect();
                assert_eq!(said, *name, "{words:?} {width}");
                for line in &lines {
                    assert!(line.text.chars().count() < width, "{:?}", line.text);
                    assert!(!line.text.contains('…'), "{:?}", line.text);
                }
            }
            assert_eq!(stops[0], 5);
            let gaps: Vec<usize> = stops[1..].windows(2).map(|w| w[1] - w[0]).collect();
            assert!(gaps.windows(2).all(|w| w[0] == w[1]), "{stops:?}");
            assert!(gaps.iter().all(|gap| *gap >= 7), "{words:?} {width}");
        }
    }
}

/// The frames of both forms, plain and in ASCII, with their tones.
#[test]
fn the_slider_matches_its_golden_frames() -> std::io::Result<()> {
    let mut got = String::new();
    for words in SCALES {
        for width in [60, 80, 119] {
            for form in [Form::Track, Form::Words] {
                let at = Some(words.len().min(2));
                let low = used(words.first().copied());
                let lines = lines(&model(words), Some(&low), at, "", form, room(width));
                got.push_str(&format!("## {} levels, {width}, {form:?}\n", words.len()));
                for line in &lines {
                    let runs: Vec<String> = line
                        .runs()
                        .map(|(tone, text)| format!("{tone:?}:{text}"))
                        .collect();
                    got.push_str(&format!("{}\n", line.text));
                    got.push_str(&format!("  tones {}\n", runs.join("|")));
                    got.push_str(&format!("  ascii {}\n", glyph::plain_text(&line.text)));
                    let wide: usize = line.text.chars().map(mapped).sum();
                    assert!(wide < width, "{:?}", line.text);
                }
            }
        }
    }
    let file =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden_effort/slider.txt");
    if std::env::var_os("WRITFOLD_BLESS").is_some() {
        std::fs::create_dir_all(file.parent().unwrap_or(&file))?;
        std::fs::write(&file, &got)?;
    }
    assert_eq!(std::fs::read_to_string(&file)?, got);
    Ok(())
}

#[test]
fn the_cursor_starts_on_the_level_in_use_and_typing_moves_it() {
    let words = SCALES[3];
    let start_of = |models: &Models, typed: &str| {
        let (_, rows) = rows(models, &format!("/effort {typed}")).unwrap_or_default();
        let at = start(&rows, used_word(&rows), typed);
        at.map(|at| rows[at].label.clone())
    };
    let at_high = models("gpt-6.3-astra", words, Some("high"));
    assert_eq!(start_of(&at_high, "").as_deref(), Some("high"));
    let unset = models("gpt-6.3-astra", words, None);
    assert_eq!(start_of(&unset, "").as_deref(), Some("default"));
    // A level that was forced and is none of the model's: the first row.
    let forced = models("gpt-6.3-astra", words, Some("hgih"));
    assert_eq!(start_of(&forced, "").as_deref(), Some("default"));
    for (typed, want) in [
        ("x", Some("xhigh")),
        ("m", Some("medium")),
        ("d", Some("default")),
        ("q", None),
    ] {
        assert_eq!(start_of(&at_high, typed).as_deref(), want, "{typed}");
    }
    let seven = models("gpt-6.3-astra", SCALES[5], None);
    assert_eq!(start_of(&seven, "m").as_deref(), Some("minimal"));
    // A model that is not in use opens on `default`.
    let other = models("another", words, Some("high"));
    let (_, rows) = rows(&other, "/model gpt-6.3-astra ").unwrap_or_default();
    assert_eq!(start(&rows, used_word(&rows), ""), Some(0));
    assert_eq!(rows[0].id, "/model gpt-6.3-astra default");
    assert_eq!(rows[2].id, "/model gpt-6.3-astra medium");
}

#[test]
fn the_track_needs_sixty_columns_and_eight_rows_above() {
    assert_eq!(form(5, 60, 8), Form::Track);
    assert_eq!(form(5, 59, 8), Form::Words);
    assert_eq!(form(5, 60, 7), Form::Words);
    assert_eq!(form(7, 60, 8), Form::Track);
    assert_eq!(form(1, 60, 8), Form::Track);
    // A terminal of 23 rows and one of 22.
    assert_eq!(form(5, 119, 23 - TRACK_CHROME), Form::Track);
    assert_eq!(form(5, 119, 22 - TRACK_CHROME), Form::Words);
}

#[test]
fn the_last_row_says_what_is_in_use_and_what_would_be_sent() {
    let said = |model: &Known, used: Option<&ModelChoice>, at, typed| {
        let lines = lines(model, used, at, typed, Form::Track, room(80));
        lines
            .last()
            .map(|line| line.text.clone())
            .unwrap_or_default()
    };
    let seven = model(SCALES[5]);
    let high = used(Some("high"));
    let other = ModelChoice {
        id: "another".into(),
        effort: None,
    };
    for (got, want) in [
        (said(&seven, Some(&high), Some(5), ""), "  ● high in use"),
        (
            said(&seven, Some(&used(None)), Some(0), ""),
            "  ● default in use: no effort is sent",
        ),
        (
            said(&seven, Some(&used(Some("none"))), Some(1), ""),
            "  ● none in use: reasoning is turned off",
        ),
        (
            said(&seven, Some(&high), Some(6), ""),
            "  ● high in use · ▼ xhigh from the next request",
        ),
        (
            said(&seven, Some(&high), Some(0), ""),
            "  ● high in use · ▼ default: no effort is sent",
        ),
        (
            said(&seven, Some(&high), Some(1), ""),
            "  ● high in use · ▼ none: reasoning is turned off",
        ),
        (
            said(&seven, Some(&other), Some(0), ""),
            "  gpt-6.3-astra is not in use · ▼ default: no effort is sent",
        ),
        (
            said(&seven, Some(&high), None, "q"),
            "  ● high in use · no level begins with q",
        ),
    ] {
        assert_eq!(got, want);
    }
}

#[test]
fn a_model_without_a_slider_says_which_it_is() {
    for (efforts, want) in [
        (
            Efforts::Takes(&[]),
            "  gpt-6.3-astra takes no effort".to_owned(),
        ),
        (
            Efforts::Unknown,
            "  the efforts of gpt-6.3-astra are not known · /effort WORD sends one".to_owned(),
        ),
    ] {
        let model = Known {
            efforts,
            ..model(&[])
        };
        let lines = lines(&model, None, None, "", Form::Track, room(100));
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, want);
        let mut models = models("gpt-6.3-astra", &[], None);
        models.all = vec![model];
        assert!(rows(&models, "/effort ").is_some_and(|(_, rows)| rows.is_empty()));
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
                        holds(&screen, (count, marked), space, &at);
                    }
                }
            }
        }
    }
}

fn holds(screen: &crate::slash::Screen, (count, marked): (usize, usize), space: usize, at: &str) {
    let text: Vec<&str> = screen.lines.iter().map(|line| line.text.as_str()).collect();
    if screen.short {
        assert!(space < 3, "{at}: {text:?}");
        assert!(text.len() == 1 && text[0].contains("too short"), "{at}");
        return;
    }
    assert!(text.len() <= space, "{at}: {} rows in {space}", text.len());
    let own = format!("❯ model-{marked} ");
    assert!(
        text.iter().any(|row| row.starts_with(&own)),
        "{at}: {text:?}"
    );
    let effort = match marked {
        1 => "takes no effort",
        0 => "[high]",
        _ => "[default]",
    };
    assert!(
        text.iter().any(|row| row.contains(effort)),
        "{at}: {text:?}"
    );
    let listed = text
        .iter()
        .filter(|row| row.contains("model-") && row.contains("window"));
    let hidden: usize = (text.iter())
        .filter(|row| row.contains("type to filter"))
        .flat_map(|row| row.split(" · "))
        .filter_map(|part| {
            let mut words = part.trim_start_matches("  … ").split(' ');
            words.next().and_then(|word| word.parse::<usize>().ok())
        })
        .sum();
    assert_eq!(listed.count() + hidden, count, "{at}: {text:?}");
}
