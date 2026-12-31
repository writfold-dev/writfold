//! One checker of finished frames over every screen, width (20..=200),
//! plain/ASCII/wide measure, and state (#1399, cells step C2), plus the
//! multi-palette `FrameAuditor` and semantic `.plate` goldens (#1923).
mod tapes;

#[path = "frame_check/auditor.rs"]
mod auditor;
#[path = "frame_check/plate.rs"]
mod plate;
#[path = "frame_check/screens.rs"]
mod screens;
#[path = "frame_check/suite.rs"]
mod suite;

use std::time::Instant;
use writfold_harness_view::cells::{Declared, Draw, Finding, Measure, Room, check};
use writfold_harness_view::line::Line;
use writfold_harness_view::tape::{Session, ascii_cells, cells};

/// Wide measure: CJK characters and `W`/`M` measure 2 cells so wide-glyph
/// paths are exercised on every screen even when fixture text is ASCII.
pub(crate) fn wide_cells(c: char) -> usize {
    if matches!(c, '界' | '中' | '文' | 'W' | 'M') {
        2
    } else {
        1
    }
}

pub(crate) fn rooms(width: usize) -> [(&'static str, Room); 3] {
    [
        (
            "plain",
            Room {
                width,
                measure: cells,
                draw: Draw::Full,
            },
        ),
        (
            "ascii",
            Room {
                width,
                measure: ascii_cells,
                draw: Draw::Marks,
            },
        ),
        (
            "wide",
            Room {
                width,
                measure: wide_cells,
                draw: Draw::Full,
            },
        ),
    ]
}

/// Check `rows` under `room`; when `mode == "ascii"`, also verify the
/// ASCII-mapped text (`glyph::plain_text`) against `width`.
pub(crate) fn verify(
    screen: &str,
    mode: &str,
    room: Room,
    rows: &[Line],
    declared: &Declared<'_>,
    failures: &mut Vec<String>,
) {
    let measure: Measure = if mode == "ascii" { cells } else { room.measure };
    let owned: Vec<Line>;
    let checked = if mode == "ascii" {
        owned = rows
            .iter()
            .map(|l| {
                let mut mapped = l.clone();
                mapped.text = writfold_harness_view::glyph::plain_text(&l.text);
                mapped
            })
            .collect();
        &owned
    } else {
        rows
    };
    let findings = check(checked, room.width, measure, declared);
    for f in findings.into_iter().take(3) {
        let sample = match &f {
            Finding::TooWide { row, .. } | Finding::Uncovered { row, .. } => {
                checked.get(*row).map(|l| l.text.as_str()).unwrap_or("")
            }
            _ => "",
        };
        failures.push(format!(
            "{screen} [{mode} w={}]: {f:?} row={sample:?}",
            room.width
        ));
    }
}

fn walk_tapes(failures: &mut Vec<String>) -> usize {
    let mut count = 0;
    for (name, tape) in tapes::all() {
        let mut session = Session::default();
        for step in &tape {
            session.step(step);
        }
        for width in 20..=200 {
            for (mode, room) in rooms(width) {
                session.scene.measure_anew();
                let shown = session.shown(room);
                let tag = format!("tape:{name}");
                verify(
                    &tag,
                    mode,
                    room,
                    &shown.live,
                    &Declared::default(),
                    failures,
                );
                if let Some(boxed) = &shown.boxed {
                    verify(
                        &format!("{tag}:box"),
                        mode,
                        room,
                        boxed,
                        &Declared::default(),
                        failures,
                    );
                }
                if let Some(opened) = &shown.opened {
                    verify(
                        &format!("{tag}:opened"),
                        mode,
                        room,
                        opened,
                        &Declared::default(),
                        failures,
                    );
                }
                verify(
                    &format!("{tag}:pager"),
                    mode,
                    room,
                    &shown.pager,
                    &Declared::default(),
                    failures,
                );
                count += 1;
            }
        }
    }
    count
}

#[test]
fn every_screen_passes_frame_check_across_widths_20_to_200() {
    let started = Instant::now();
    let mut failures = Vec::new();
    let frames_checked = walk_tapes(&mut failures) + screens::walk_all(&mut failures);
    let elapsed = started.elapsed();
    eprintln!(
        "frame_check: checked {frames_checked} screen/width/mode combinations in {:.2}s ({} findings)",
        elapsed.as_secs_f64(),
        failures.len()
    );
    let mut by_screen: std::collections::BTreeMap<String, (usize, String)> =
        std::collections::BTreeMap::new();
    for item in &failures {
        let key = item.split(' ').next().unwrap_or(item).to_owned();
        let entry = by_screen.entry(key).or_insert_with(|| (0, item.clone()));
        entry.0 += 1;
    }
    let mut summary = String::new();
    for (screen, (count, sample)) in &by_screen {
        summary.push_str(&format!("- {screen} ({count} hits): {sample}\n"));
    }
    assert!(
        failures.is_empty(),
        "{} frame check findings across {} screens:\n{summary}",
        failures.len(),
        by_screen.len()
    );
}
