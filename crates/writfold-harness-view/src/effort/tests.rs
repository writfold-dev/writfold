use super::*;
use crate::cells::{Draw, cells};
use crate::{glyph, models::Efforts};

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
fn columns_of(line: &Line, glyph: char) -> Vec<usize> {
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
                    (Some(&used(None)), None),
                    Some(at),
                    "",
                    Form::Track,
                    room(width),
                );
                assert_eq!(lines.len(), 8);
                let marker = columns_of(&lines[3], '▼');
                assert_eq!(marker.len(), 1, "{words:?} {width} {name}");
                let stop = marker[0];
                stops.push(stop);
                let under = lines[4].text.chars().nth(stop);
                assert!(matches!(under, Some('○' | '●')), "{words:?} {width} {name}");
                let start = stop - (name.len() - 1) / 2;
                let said: String = lines[5].text.chars().skip(start).take(name.len()).collect();
                assert_eq!(said, *name, "{words:?} {width}");
                for line in &lines {
                    assert!(line.text.chars().count() <= width, "{:?}", line.text);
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
                let lines = lines(&model(words), (Some(&low), None), at, "", form, room(width));
                got.push_str(&format!("## {} levels, {width}, {form:?}\n", words.len()));
                for line in &lines {
                    let runs: Vec<String> = line
                        .runs()
                        .map(|(tone, text)| format!("{tone:?}:{text}"))
                        .collect();
                    got.push_str(&format!("{}\n", line.text));
                    got.push_str(&format!("  tones {}\n", runs.join("|")));
                    got.push_str(&format!("  ascii {}\n", glyph::plain_text(&line.text)));
                    let wide: usize = cells(&line.text, mapped);
                    assert!(wide <= width, "{:?}", line.text);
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
        let lines = lines(model, (used, None), at, typed, Form::Track, room(80));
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
        let lines = lines(&model, (None, None), None, "", Form::Track, room(100));
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text, want);
        let mut models = models("gpt-6.3-astra", &[], None);
        models.all = vec![model];
        assert!(rows(&models, "/effort ").is_some_and(|(_, rows)| rows.is_empty()));
    }
}

#[test]
fn a_model_not_in_use_starts_on_the_effort_it_starts_on() {
    let mut other = models("another", SCALES[3], Some("low"));
    other
        .starts
        .insert("gpt-6.3-astra".to_owned(), "high".to_owned());
    let (_, rows) = rows(&other, "/model gpt-6.3-astra ").unwrap_or_default();
    let at = start(&rows, used_word(&rows), "");
    assert_eq!(at.map(|at| rows[at].label.as_str()), Some("high"));
}

/// The level `default` stands for is in parentheses on the track and in the
/// words, and the last row names it (#1573). No cell moves.
#[test]
fn the_level_default_stands_for_is_marked_where_it_is_said() {
    let model = model(SCALES[3]);
    let high = used(Some("high"));
    for form in [Form::Track, Form::Words] {
        let text = |own, at| {
            let lines = lines(&model, (Some(&high), own), at, "", form, room(80));
            lines.into_iter().map(|line| line.text).collect::<Vec<_>>()
        };
        let marked = text(Some("medium"), Some(0));
        assert!(marked.iter().any(|line| line.contains("(medium)")));
        assert!(marked.iter().any(|line| line.ends_with("so medium")));
        let plain = text(None, Some(0));
        assert!(plain.iter().all(|line| !line.contains("(medium)")));
        let unmarked: Vec<String> = (marked.iter().zip(&plain))
            .filter(|(marked, _)| !marked.ends_with("so medium"))
            .map(|(marked, _)| marked.replace(['(', ')'], " "))
            .collect();
        let trimmed: Vec<String> = (plain.iter())
            .filter(|line| !line.ends_with("no effort is sent"))
            .map(|line| line.replace(['(', ')'], " "))
            .collect();
        assert_eq!(
            unmarked.iter().map(|l| l.trim_end()).collect::<Vec<_>>(),
            trimmed.iter().map(|l| l.trim_end()).collect::<Vec<_>>()
        );
    }
}
