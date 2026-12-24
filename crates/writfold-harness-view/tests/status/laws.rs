//! What holds of the line at every width: nothing is wider than the
//! terminal, a value that changes moves nothing, and `esc` is never lost.
use super::states::{self, IDLE, State, at, counted, share};
use writfold_harness::event::Mode;
use writfold_harness_view::{
    layout::Room,
    line::Line,
    markdown::Draw,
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

fn drawn(state: &State, width: usize) -> [Line; 3] {
    status::lines(&state.fields, state.held, state.asked, room(width))
}

fn wide(text: &str) -> usize {
    text.chars().map(cells).sum()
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
                assert!(used < width, "{width} {}: {used}: {}", state.name, row.text);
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
        assert!(all.contains("4% left"), "{width}: {all}");
        assert!(all.contains('!'), "{width}: {all}");
    }
}

/// Where each part of the line starts: folder, mode, words, branch, model,
/// plan, context, keys and news.
fn starts(fields: &Fields, held: Held, width: usize) -> Vec<Option<usize>> {
    let [first, second, third] = status::lines(fields, held, None, room(width));
    let two = width < 80;
    let mode_row = if two { &second } else { &first };
    let branch_row = if two { &first } else { &second };
    let mode = match fields.mode {
        Mode::Confirm => cell_of(mode_row, "confirm"),
        Mode::Auto => cell_of(mode_row, "auto "),
        Mode::Flow => cell_of(mode_row, "flow"),
        Mode::Open => cell_of(mode_row, "OPEN"),
    };
    vec![
        cell_of(&first, "~/").or_else(|| cell_of(&first, "harbor")),
        mode,
        cell_of(branch_row, "fix/"),
        cell_of(&second, "gpt-"),
        cell_of(&first, "weekly"),
        cell_of(&second, "context"),
        cell_of(&third, "esc"),
        cell_of(&third, "Using ").or_else(|| cell_of(&third, "API key")),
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
        let right = width - if width >= 117 { 33 } else { 21 };
        let middle = match width {
            117.. => Some((width - 74).min(66)),
            96.. => Some((width - 61).min(66)),
            80.. => Some(width - 45),
            _ => None,
        };
        let shares = width >= 60;
        assert_eq!(got.get(1), Some(&Some(middle.unwrap_or(2))), "{width}");
        assert_eq!(got.get(3), Some(&Some(middle.unwrap_or(11))), "{width}");
        assert_eq!(got.get(4), Some(&shares.then_some(right)), "{width}");
        assert_eq!(got.get(5), Some(&shares.then_some(right)), "{width}");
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
                .any(|hint| hint.keys.starts_with("esc"));
            let decides = matches!(state.held, Held::Decide(_));
            if has_esc && !decides && state.name != "copy_failed" {
                assert!(
                    third.text.contains("esc"),
                    "{width} {}: {}",
                    state.name,
                    third.text
                );
            }
        }
    }
}
