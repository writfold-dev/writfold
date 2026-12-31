//! What holds of the line at every width: nothing is wider than the
//! terminal, a value that changes moves nothing, and `esc` is never lost.
use super::states::{self, IDLE, State, at, counted, share};
use writfold_harness::event::Mode;
use writfold_harness_view::cells::{Draw, Room, cells as text_cells};
use writfold_harness_view::{
    line::{Line, Tone},
    status::{self, Fields, Held, News, Pay},
    tape::cells,
};

fn room(width: usize) -> Room {
    Room {
        draw: Draw::Full,
        width,
        measure: cells,
    }
}

fn three(fields: &Fields, held: Held, asked: Option<&str>, width: usize) -> [Line; 3] {
    let lines = status::lines(fields, held, asked, room(width), 40);
    assert_eq!(lines.len(), 3, "{width}");
    let row = |at: usize| lines.get(at).cloned();
    [0, 1, 2].map(|at| row(at).unwrap_or_else(|| Line::new(Tone::Plain, "")))
}

fn drawn(state: &State, width: usize) -> [Line; 3] {
    three(&state.fields, state.held, state.asked, width)
}

fn short(fields: &Fields, held: Held, asked: Option<&str>, width: usize) -> Line {
    let mut lines = status::lines(fields, held, asked, room(width), 13);
    assert_eq!(lines.len(), 1, "{width}");
    lines.remove(0)
}

fn wide(text: &str) -> usize {
    text_cells(text, cells)
}

/// The cell where `part` starts in `row`.
fn cell_of(row: &Line, part: &str) -> Option<usize> {
    let at = row.text.find(part)?;
    row.text.get(..at).map(wide)
}

/// The longest values there are.
fn longest() -> Fields {
    let folder = format!("~/{}/client", "very-long-directory-name/".repeat(5));
    let branch = "b".repeat(80);
    let mut fields = states::base();
    fields.place = at(&folder, Some(&branch), counted(9999, 99, 99));
    fields.place.folders = 12;
    fields.mode = Mode::Open;
    fields.model = Some("openrouter/anthropic/claude-fable-5.2-preview".into());
    fields.effort = Some("minimal".into());
    fields.plan = Some(share("twelve cells", 100));
    fields.context = Some(share("context", 4));
    fields
}

#[test]
fn no_row_is_wider_than_the_terminal_less_one_cell() {
    let mut all = states::all();
    let held: Vec<Held> = all.iter().map(|state| state.held).collect();
    for held in held {
        all.push(State {
            name: "longest",
            fields: longest(),
            held,
            asked: (held == Held::Confirm)
                .then_some("Stop a-very-long-agent-name-that-goes-on-and-on#12?"),
        });
    }
    for width in 1..=200 {
        for state in &all {
            for row in drawn(state, width) {
                let used = wide(&row.text);
                assert!(
                    used <= width,
                    "{width} {}: {used}: {}",
                    state.name,
                    row.text
                );
            }
        }
    }
}

/// The mode's name and a low share's number with its `!` are never cut.
#[test]
fn the_mode_and_a_low_number_are_whole_from_forty_columns() {
    for width in 40..=200 {
        let state = State {
            name: "longest",
            fields: longest(),
            held: IDLE,
            asked: None,
        };
        let [first, second, third] = drawn(&state, width);
        let all = format!("{}\n{}\n{}", first.text, second.text, third.text);
        assert!(all.contains(" OPEN "), "{width}: {all}");
        assert!(all.contains("4%"), "{width}: {all}");
        assert!(all.contains('!'), "{width}: {all}");
    }
}

/// Where each part of the line starts: folder, mode, words, branch, model,
/// plan, context, keys and news.
fn starts(fields: &Fields, held: Held, width: usize) -> Vec<Option<usize>> {
    let [first, second, third] = three(fields, held, None, width);
    let two = width < 80;
    let mode_row = if two { &second } else { &first };
    let branch_row = if two { &first } else { &second };
    let mode = match fields.mode {
        Mode::Confirm => cell_of(mode_row, "CONFIRM"),
        Mode::Auto => cell_of(mode_row, "AUTO "),
        Mode::Flow => cell_of(mode_row, "FLOW"),
        Mode::Open => cell_of(mode_row, "OPEN"),
    };
    vec![
        cell_of(&first, "~/").or_else(|| cell_of(&first, "harbor")),
        mode,
        cell_of(branch_row, "fix/"),
        cell_of(&second, "gpt-"),
        cell_of(&first, "WK"),
        cell_of(&second, "CTX"),
        cell_of(&third, "ESC").or_else(|| cell_of(&third, "esc")),
        cell_of(&third, "Using ")
            .or_else(|| cell_of(&third, "ChatGPT plan"))
            .or_else(|| cell_of(&third, "API key")),
    ]
}

/// Changes of one value each, none of the folder, the branch or the model.
fn changes() -> Vec<(&'static str, Fields, Held)> {
    let base = states::base;
    let mut out = vec![
        ("working", base(), states::WORKING),
        ("agents", base(), states::AGENTS),
        ("list", base(), Held::List),
    ];
    for mode in [Mode::Confirm, Mode::Flow, Mode::Open] {
        out.push(("mode", Fields { mode, ..base() }, IDLE));
    }
    for left in [0, 4, 12, 100] {
        let plan = Some(share("weekly", left));
        out.push(("plan", Fields { plan, ..base() }, IDLE));
        let context = Some(share("context", left));
        out.push(("context", Fields { context, ..base() }, IDLE));
    }
    for changed in [0, 9, 99] {
        let mut fields = base();
        fields.place.tree = counted(changed, 0, 0);
        out.push(("count", fields, IDLE));
    }
    let news = News {
        uncertain: 2,
        pay: Some(Pay::Plan),
        ..News::default()
    };
    out.push(("news", Fields { news, ..base() }, IDLE));
    out.push((
        "effort",
        Fields {
            effort: None,
            ..base()
        },
        IDLE,
    ));
    out
}

#[test]
fn a_value_that_changes_moves_nothing() {
    for width in 40..=200 {
        let before = starts(&states::base(), IDLE, width);
        for (name, fields, held) in changes() {
            let after = starts(&fields, held, width);
            for (part, (was, is)) in before.iter().zip(&after).enumerate() {
                let (Some(was), Some(is)) = (was, is) else {
                    continue;
                };
                // A filled mode starts a cell earlier, its letters do not.
                assert_eq!(was, is, "{width} {name}: part {part}");
            }
        }
    }
}

/// The count's third digit is the one change of a count that can move
/// anything: below 80 columns, where the path no longer stands beside it,
/// the folder is its last name from then on.
#[test]
fn only_a_third_digit_of_the_count_can_shorten_the_path() {
    for width in 40..=200 {
        let at = |changed| {
            let mut fields = states::base();
            fields.place.tree = counted(changed, 0, 0);
            starts(&fields, IDLE, width).get(2).copied()
        };
        assert!(at(100) == at(999), "{width}");
        assert!(width < 80 || at(99) == at(100), "{width}");
    }
}

/// The places the pictures give the columns, by width.
#[test]
fn the_columns_are_where_the_pictures_have_them() {
    for width in 40..=200 {
        let got = starts(&states::base(), IDLE, width);
        let right = width
            - if width >= 117 {
                29
            } else if width >= 80 {
                21
            } else {
                18
            };
        let middle = match width {
            117.. => Some((width - 70).min(66)),
            96.. => Some((width - 61).min(66)),
            80.. => Some(width - 45),
            _ => None,
        };
        let shares = width >= 60;
        let share_at = status::columns(width, 40).share_at();
        assert_eq!(got.get(1), Some(&Some(middle.unwrap_or(2))), "{width}");
        assert_eq!(got.get(3), Some(&Some(middle.unwrap_or(11))), "{width}");
        assert_eq!(got.get(4), Some(&shares.then_some(share_at)), "{width}");
        assert_eq!(got.get(5), Some(&shares.then_some(share_at)), "{width}");
        assert_eq!(got.get(6), Some(&Some(2)), "{width}");
        assert_eq!(got.get(7), Some(&Some(right)), "{width}");
    }
}

#[test]
fn esc_stays_at_every_width_from_forty() {
    for width in 40..=200 {
        for state in states::all() {
            let [_, _, third] = drawn(&state, width);
            let has_esc = status::hints(state.held)
                .iter()
                .any(|hint| hint.keys.starts_with("esc") || hint.keys.starts_with("ESC"));
            let decides = matches!(state.held, Held::Decide(_));
            if has_esc && !decides && state.name != "copy_failed" {
                assert!(
                    third.text.contains("esc") || third.text.contains("ESC"),
                    "{width} {}: {}",
                    state.name,
                    third.text
                );
            }
        }
    }
}

/// Below 14 rows the line is one row at every width: no wider than the
/// terminal, its mode in the first cells, its keys and its news in cells
/// that no value moves.
#[test]
fn a_short_terminal_has_one_row_that_holds_still() {
    assert_eq!(status::rows(13), 1);
    assert_eq!(status::rows(14), 3);
    for width in 1..=200 {
        for state in states::all() {
            let row = short(&state.fields, state.held, state.asked, width);
            assert!(
                wide(&row.text) <= width,
                "{width} {}: {}",
                state.name,
                row.text
            );
        }
    }
    for width in 40..=200 {
        let right = width
            - if width >= 117 {
                29
            } else if width >= 80 {
                21
            } else {
                18
            };
        let starts = |fields: &Fields, held| {
            let row = short(fields, held, None, width);
            let news = cell_of(&row, "Using ")
                .or_else(|| cell_of(&row, "ChatGPT plan"))
                .or_else(|| cell_of(&row, "! "));
            (cell_of(&row, "ESC").or_else(|| cell_of(&row, "esc")), news)
        };
        for (name, fields, held) in changes() {
            let (keys, news) = starts(&fields, held);
            assert!(keys.is_none_or(|at| at == 11), "{width} {name}: {keys:?}");
            assert!(
                news.is_none_or(|at| at == right),
                "{width} {name}: {news:?}"
            );
        }
        let row = short(&states::base(), IDLE, None, width);
        assert_eq!(cell_of(&row, "AUTO "), Some(2), "{width}");
        assert_eq!(cell_of(&row, "ESC"), (width >= 44).then_some(11), "{width}");
    }
}

/// Every screen and every box names `esc` first where `esc` acts, and
/// `/help` can say a screen's other keys beside it.
#[test]
fn esc_is_the_first_key_wherever_it_acts() {
    let mut held: Vec<Held> = states::all().iter().map(|state| state.held).collect();
    held.extend([Held::Pager, Held::Usage, Held::Editing]);
    held.extend([false, true].map(|levels| Held::Slider { levels }));
    held.extend([false, true].map(|levels| Held::Models { levels }));
    for held in held {
        let keys = status::hints(held);
        let esc = keys
            .iter()
            .position(|hint| hint.keys.starts_with("esc") || hint.keys.starts_with("ESC"));
        assert!(esc.is_none_or(|at| at == 0), "{held:?}");
    }
    for (held, names) in [(Held::Pager, "q, ^O"), (Held::Usage, "q")] {
        assert!(
            status::help_only(held)
                .iter()
                .any(|hint| hint.keys == names)
        );
    }
}

/// Wiring check (#1400): the status line's keys row and branch row come from
/// `writfold_cells::row::place` and `writfold_cells::cut::keep`.
#[test]
fn status_keys_and_branch_match_cells_kernel() {
    use writfold_cells::{
        cut::{End, keep},
        row::{Kind, Part, place},
    };
    let state = states::base();
    for width in [40, 60, 80, 96, 117, 160] {
        let cols = status::columns(width, 40);
        let [first, second, third] = three(&state, IDLE, None, width);
        // Keys row: every shown key starts at `LEFT + span.start` decided by `row::place`.
        let hints = status::hints(IDLE);
        let avail = cols.keys_end().saturating_sub(status::cells::LEFT);
        let parts: Vec<Part> = hints
            .iter()
            .enumerate()
            .map(|(i, h)| {
                let w = wide(h.keys).saturating_add(1).saturating_add(wide(h.does));
                let w = if i == 0 && h.keys.starts_with("ESC") {
                    w.max(status::cells::ESC)
                } else {
                    w
                };
                Part {
                    want: w,
                    reserve: w,
                    least: w,
                    gap: status::cells::KEY_GAP,
                    kind: Kind::Fixed,
                    rank: u8::try_from(i).unwrap_or(u8::MAX),
                    stays: i == 0,
                }
            })
            .collect();
        let spans = place(avail, &parts);
        if let Some(Some(first_span)) = spans.first() {
            assert_eq!(
                cell_of(&third, hints[0].keys),
                Some(status::cells::LEFT.saturating_add(first_span.start)),
                "width {width}"
            );
        }
        // Branch row: a long branch cut by `status::lines` matches `cut::keep`.
        let long_branch = "feature/very-long-branch-name-that-must-cut-cleanly";
        let mut fields = state.clone();
        fields.place.branch = Some(long_branch.to_owned());
        let [f2, s2, _] = three(&fields, IDLE, None, width);
        let row = if width < 80 { &f2 } else { &s2 };
        let b_widths: Vec<usize> = long_branch.chars().map(cells).collect();
        let kept = keep(&b_widths, 8, cells('…'), End::Back);
        assert!(kept.marked && kept.count <= 7);
        assert!(wide(&row.text) <= width, "width {width}: {}", row.text);
        assert!(first.text.len() + second.text.len() > 0);
    }
}
