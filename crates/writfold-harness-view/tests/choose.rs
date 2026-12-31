//! Golden frames and reducer property tests for `writfold-agent choose` (#1155).
use writfold_harness_view::cells::{Draw, Room};
use writfold_harness_view::choose::{Does, Key, Outcome, Row, Spec, State};
use writfold_harness_view::glyph;
use writfold_harness_view::tape::{ascii_cells, cells};

fn sample_rows() -> Vec<Row> {
    vec![
        Row {
            id: "plugin".into(),
            label: "Claude Code plugin".into(),
            says: "hooks and skills, so Claude Code works under a project's rules".into(),
            does: vec![
                Does {
                    label: "runs".into(),
                    text: "$ claude plugin marketplace add writfold-dev/writfold".into(),
                },
                Does {
                    label: "runs".into(),
                    text: "$ claude plugin install writfold@writfold".into(),
                },
                Does {
                    label: "writes".into(),
                    text: "Claude Code's own records under ~/.claude; this installer writes nothing there".into(),
                },
            ],
        },
        Row {
            id: "crawl".into(),
            label: "The crawler".into(),
            says: "fetches web pages into a snapshot store a KB can cite".into(),
            does: vec![
                Does {
                    label: "fetches".into(),
                    text: "writfold-crawl, 2.9 MiB, checked by SHA-256 as the others were".into(),
                },
                Does {
                    label: "writes".into(),
                    text: "~/.local/bin/writfold-crawl".into(),
                },
            ],
        },
        Row {
            id: "path".into(),
            label: "PATH".into(),
            says: "so that a new terminal finds `writfold`".into(),
            does: vec![
                Does {
                    label: "adds".into(),
                    text: "export PATH=\"$HOME/.local/bin:$PATH\"  # added by the Writfold installer".into(),
                },
                Does {
                    label: "to".into(),
                    text: "the end of ~/.bashrc, once; nothing else in the file changes".into(),
                },
                Does {
                    label: "why".into(),
                    text: "~/.local/bin is not on your PATH now".into(),
                },
            ],
        },
    ]
}

fn spec_with(count: usize) -> Spec {
    Spec {
        title: "Optional".into(),
        lead: "Writfold is installed. Add anything else?".into(),
        note: Some("None of these is needed to start.".into()),
        rows: sample_rows().into_iter().take(count).collect(),
    }
}

fn render(state: &State, width: usize, ascii: bool) -> String {
    let room = Room {
        width,
        measure: if ascii { ascii_cells } else { cells },
        draw: if state.bare || ascii {
            Draw::Marks
        } else {
            Draw::Full
        },
    };
    let lines = state.paint(room);
    let mut rows = Vec::with_capacity(lines.len());
    for line in &lines {
        let text = if ascii {
            glyph::plain_text(&line.text)
        } else {
            line.text.clone()
        };
        let used = writfold_harness_view::cells::cells(&text, cells);
        assert!(used <= width, "row wider than {width} ({used}): {text:?}");
        rows.push(text.trim_end().to_owned());
    }
    format!("{}\n", rows.join("\n"))
}

fn golden(name: &str, got: &str) -> Result<(), std::io::Error> {
    let dir = format!("{}/tests/golden_choose", env!("CARGO_MANIFEST_DIR"));
    let file = format!("{dir}/{name}.txt");
    if std::env::var_os("BLESS").is_some() {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(&file, got)?;
    }
    assert_eq!(std::fs::read_to_string(&file)?, got, "{name}");
    Ok(())
}

#[test]
fn golden_frames_across_widths_row_counts_ticks_no_color_and_ascii() -> Result<(), std::io::Error> {
    // 3 rows, none ticked at 100, 80, 60 cols
    let s3_none = State::new(spec_with(3));
    golden("3rows-none-100", &render(&s3_none, 100, false))?;
    golden("3rows-none-80", &render(&s3_none, 80, false))?;
    golden("3rows-none-60", &render(&s3_none, 60, false))?;

    // 3 rows, two ticked (1 and 3), focused on PATH at 100 and 80
    let mut s3_two = State::new(spec_with(3));
    s3_two.key(Key::Digit(1));
    s3_two.key(Key::Digit(3));
    golden("3rows-two-100", &render(&s3_two, 100, false))?;

    // 3 rows, all ticked at 80
    let mut s3_all = State::new(spec_with(3));
    s3_all.key(Key::Digit(1));
    s3_all.key(Key::Digit(2));
    s3_all.key(Key::Digit(3));
    golden("3rows-all-80", &render(&s3_all, 80, false))?;

    // 2 rows, one ticked, NO_COLOR + ASCII
    let mut s2_ascii = State::new(spec_with(2));
    s2_ascii.bare = true;
    s2_ascii.key(Key::Digit(1));
    s2_ascii.key(Key::Down);
    golden("2rows-one-nocolor-80", &render(&s2_ascii, 80, false))?;
    golden("2rows-one-ascii-80", &render(&s2_ascii, 80, true))?;

    // 1 row, unticked and ticked
    let mut s1 = State::new(spec_with(1));
    golden("1row-none-80", &render(&s1, 80, false))?;
    s1.key(Key::Space);
    golden("1row-one-80", &render(&s1, 80, false))?;
    Ok(())
}

#[test]
fn does_area_keeps_fixed_height_across_focus_changes() {
    for width in [60_usize, 80, 100] {
        let mut state = State::new(spec_with(3));
        let room = Room {
            width,
            measure: cells,
            draw: Draw::Full,
        };
        let first_height = state.paint(room).len();
        state.key(Key::Down);
        assert_eq!(state.paint(room).len(), first_height, "width={width} row 2");
        state.key(Key::Down);
        assert_eq!(state.paint(room).len(), first_height, "width={width} row 3");
    }
}

/// Deterministic xorshift64 for exhaustive reducer property testing (L5).
fn next_u64(seed: &mut u64) -> u64 {
    let mut x = *seed;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *seed = x;
    x
}

#[test]
fn reducer_property_l5_parity_esc_and_navigation_only() {
    let mut seed = 0x5EED_1155_C400_5E01_u64;
    for row_count in 1..=5 {
        let spec = Spec {
            title: "Optional".into(),
            lead: "Choose".into(),
            note: None,
            rows: (0..row_count)
                .map(|i| Row {
                    id: format!("row-{i}"),
                    label: format!("Row {}", i + 1),
                    says: "desc".into(),
                    does: Vec::new(),
                })
                .collect(),
        };
        for _case in 0..200 {
            let mut state = State::new(spec.clone());
            let mut focus = 0_usize;
            let mut toggles = vec![0_usize; row_count];
            let steps = usize::try_from(next_u64(&mut seed) % 32).unwrap_or(0);
            let mut any_toggle_key = false;
            for _ in 0..steps {
                let kind = next_u64(&mut seed) % 4;
                let key = match kind {
                    0 => {
                        focus = focus.saturating_sub(1);
                        Key::Up
                    }
                    1 => {
                        if focus + 1 < row_count {
                            focus += 1;
                        }
                        Key::Down
                    }
                    2 => {
                        any_toggle_key = true;
                        toggles[focus] += 1;
                        Key::Space
                    }
                    _ => {
                        any_toggle_key = true;
                        let d = u8::try_from((next_u64(&mut seed) % 9) + 1).unwrap_or(1);
                        let idx = usize::from(d - 1);
                        if idx < row_count {
                            toggles[idx] += 1;
                            focus = idx;
                        }
                        Key::Digit(d)
                    }
                };
                assert_eq!(state.key(key), Outcome::Continue);
            }
            let expected: Vec<String> = (0..row_count)
                .filter(|&i| toggles[i] % 2 == 1)
                .map(|i| format!("row-{i}"))
                .collect();
            let mut esc_state = state.clone();
            assert_eq!(esc_state.key(Key::Esc), Outcome::Finished(Vec::new()));
            let mut quit_state = state.clone();
            assert_eq!(quit_state.key(Key::Quit), Outcome::Finished(Vec::new()));
            let mut ctrlc_state = state.clone();
            assert_eq!(ctrlc_state.key(Key::CtrlC), Outcome::Interrupted);
            assert_eq!(state.key(Key::Enter), Outcome::Finished(expected.clone()));
            if !any_toggle_key {
                assert!(expected.is_empty());
            }
        }
        // Navigation-only sequence (no Space and no Digit) always returns empty.
        let mut nav = State::new(spec);
        for _ in 0..30 {
            let k = if next_u64(&mut seed).is_multiple_of(2) {
                Key::Up
            } else {
                Key::Down
            };
            assert_eq!(nav.key(k), Outcome::Continue);
        }
        assert_eq!(nav.key(Key::Enter), Outcome::Finished(Vec::new()));
    }
}
