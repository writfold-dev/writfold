//! The `/mode` screen (#1435) against golden frames, over the answers of a
//! real engine. `WRITFOLD_BLESS=1 cargo test -p writfold-harness-view --test
//! modes` rewrites them; read the frames against docs/design/modes.md.
use std::path::PathBuf;
use writfold_harness::{
    engine::Engine,
    event::{Mode, ModesShown, Row},
    standings::{Reach, Standing, Standings, Words},
};
use writfold_harness_view::cells::{Draw, Room, cells as text_cells};
use writfold_harness_view::{
    modes::{self, Choosing, Here},
    status::{self, Fields, Held},
    tape::{ascii_cells, cells},
    usage::Key,
};

/// What the host starts with: no file says anything.
fn silent() -> Standings {
    Standings {
        operator: Words::default(),
        ..Standings::default()
    }
}

fn shown(standings: Standings) -> ModesShown {
    Engine::new().0.with_standings(standings).modes_shown()
}

/// Files that speak, a site, a command never run outside, and yeses given.
fn spoken() -> ModesShown {
    let mut standings = silent().says(&[(Reach::Publish, Standing::Off)]);
    standings.never_outside = vec![
        vec!["rm".to_owned()],
        vec!["cargo".into(), "publish".into()],
    ];
    standings.web_operator = vec!["https://docs.rs".to_owned()];
    let mut shown = shown(standings);
    shown.allowed = vec![(Row::Network, 2), (Row::Commit, 1)];
    shown.work = 2;
    shown
}

const HERE: Here = Here {
    mode: Mode::Flow,
    ceiling: Mode::Open,
};

fn frame(
    shown: &ModesShown,
    (here, keys): (Here, &[Key]),
    (width, height, ascii): (usize, usize, bool),
) -> String {
    let room = Room {
        width,
        measure: if ascii { ascii_cells } else { cells },
        draw: if ascii { Draw::Marks } else { Draw::Full },
    };
    let mut choosing = Choosing::on(here.mode);
    for key in keys {
        let laid = modes::screen(&choosing, shown, here, room, height, None);
        choosing.key(*key, laid.body.len(), laid.page);
    }
    let laid = modes::screen(&choosing, shown, here, room, height, None);
    assert_eq!(laid.rows.len(), height);
    laid.rows
        .iter()
        .map(|line| {
            let text = match ascii {
                true => writfold_harness_view::glyph::plain_text(&line.text),
                false => line.text.clone(),
            };
            let wide: usize = text_cells(&text, room.measure);
            assert!(wide <= width, "{wide} > {width}: {text}");
            format!("{}\n", text.trim_end())
        })
        .collect()
}

fn check(name: &str, got: &str) -> Result<(), Box<dyn std::error::Error>> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden_modes");
    let file = dir.join(format!("{name}.txt"));
    if std::env::var_os("WRITFOLD_BLESS").is_some() {
        std::fs::write(&file, got)?;
    }
    let wanted =
        std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}; bless it", file.display()))?;
    assert_eq!(wanted, got, "{name}");
    Ok(())
}

#[test]
fn the_screen_at_the_drawn_widths() -> Result<(), Box<dyn std::error::Error>> {
    let shown = shown(silent());
    for width in [119, 80, 60] {
        check(
            &format!("flow{width}"),
            &frame(&shown, (HERE, &[]), (width, 30, false)),
        )?;
    }
    check("ascii60", &frame(&shown, (HERE, &[]), (60, 30, true)))
}

#[test]
fn open_says_who_commands_run_as_and_what_still_stops() -> Result<(), Box<dyn std::error::Error>> {
    let plain = shown(silent());
    check(
        "open80",
        &frame(&plain, (HERE, &[Key::Down]), (80, 30, false)),
    )?;
    let kept = spoken();
    check(
        "open_kept80",
        &frame(&kept, (HERE, &[Key::Down]), (80, 34, false)),
    )
}

#[test]
fn files_and_yeses_are_named() -> Result<(), Box<dyn std::error::Error>> {
    let shown = spoken();
    for width in [119, 60] {
        check(
            &format!("spoken{width}"),
            &frame(&shown, (HERE, &[]), (width, 34, false)),
        )?;
    }
    Ok(())
}

#[test]
fn a_mode_above_the_ceiling_has_no_enter() -> Result<(), Box<dyn std::error::Error>> {
    let here = Here {
        mode: Mode::Auto,
        ceiling: Mode::Auto,
    };
    check(
        "ceiling80",
        &frame(&shown(silent()), (here, &[Key::Down]), (80, 30, false)),
    )
}

#[test]
fn a_short_screen_lists_the_modes_in_a_row_and_scrolls() -> Result<(), Box<dyn std::error::Error>> {
    let shown = spoken();
    check("short80", &frame(&shown, (HERE, &[]), (80, 12, false)))?;
    check(
        "short80_end",
        &frame(&shown, (HERE, &[Key::Bottom]), (80, 12, false)),
    )?;
    check("short60", &frame(&shown, (HERE, &[]), (60, 10, false)))
}

/// Where a file keeps commands in the sandbox, no row of the status line says
/// there is none, at any width.
#[test]
fn the_status_line_says_sandboxed_where_commands_are() {
    for kept in [false, true] {
        for width in [119, 80, 60, 40] {
            let room = Room {
                width: width - 1,
                measure: cells,
                draw: Draw::Full,
            };
            let fields = Fields {
                mode: Mode::Open,
                open_kept: kept,
                network: false,
                ..Fields::default()
            };
            let idle = Held::Prompt {
                working: false,
                rows: false,
            };
            for height in [40, 8] {
                let lines = status::lines(&fields, idle, None, room, height);
                let said: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
                let said = said.join("\n");
                assert_eq!(said.contains("sandboxed"), kept, "{width}x{height}: {said}");
                assert_eq!(
                    said.contains("no sandbox"),
                    !kept,
                    "{width}x{height}: {said}"
                );
            }
        }
    }
}
