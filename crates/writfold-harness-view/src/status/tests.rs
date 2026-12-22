use super::*;

fn one(_: char) -> usize {
    1
}

fn room(width: usize) -> Room {
    Room {
        draw: crate::markdown::Draw::Full,
        width,
        measure: one,
    }
}

fn full() -> Fields {
    Fields {
        model: Some("fable-5.2".into()),
        plan: false,
        branch: Some("fix/timeout-default".into()),
        confirm: true,
        ctx: Some(18),
        agents: Some(3),
        owes: Some("gate unit".into()),
        uncertain: 2,
        session: Some("s-20261218".into()),
    }
}

#[test]
fn the_fields_are_in_one_order() {
    let line = first(&full(), room(200));
    assert!(line.text.starts_with(
        "╭─ fable-5.2 · fix/timeout-default · confirm · ctx 18% ▰▰▱▱▱▱▱▱ · 3 agents · owes: gate unit · 2 uncertain calls"
    ), "{}", line.text);
    assert!(line.text.ends_with("s-20261218"));
    assert!(
        line.runs()
            .any(|run| run == (Tone::Warn, "owes: gate unit"))
    );
    assert!(
        line.runs()
            .any(|run| run == (Tone::Warn, "2 uncertain calls"))
    );
    assert!(line.runs().any(|run| run == (Tone::Accent, "fable-5.2")));
}

#[test]
fn a_field_that_is_not_known_is_left_out() {
    let fields = Fields {
        model: Some("m".into()),
        ..Fields::default()
    };
    assert_eq!(first(&fields, room(80)).text, "╭─ m · auto");
    let fields = Fields {
        uncertain: 1,
        ..fields
    };
    assert_eq!(
        first(&fields, room(80)).text,
        "╭─ m · auto · 1 uncertain call"
    );
}

/// Narrow rule: the session id goes first, then the agent count, then
/// the meter's cells, then the branch is cut, and `owes` and
/// `uncertain` stay.
#[test]
fn a_narrow_line_drops_in_the_designed_order() {
    let fields = full();
    let at = |width| first(&fields, room(width)).text;
    assert!(at(130).contains("s-20261218"));
    let no_id = at(120);
    assert!(
        !no_id.contains("s-20261218") && no_id.contains("3 agents"),
        "{no_id}"
    );
    let no_agents = at(105);
    assert!(
        !no_agents.contains("agents") && no_agents.contains("▰▰"),
        "{no_agents}"
    );
    let no_cells = at(95);
    assert!(
        no_cells.contains("ctx 18%") && !no_cells.contains('▰'),
        "{no_cells}"
    );
    assert!(no_cells.contains("fix/timeout-default"), "{no_cells}");
    let cut = at(78);
    assert!(cut.contains('…') && cut.contains("fix/"), "{cut}");
    for width in [70, 60, 50, 44, 40] {
        let line = at(width);
        assert!(
            line.contains("owes: gate unit") && line.contains("2 uncertain calls"),
            "{width}: {line}"
        );
    }
}

#[test]
fn at_every_width_neither_line_wraps_and_what_is_owed_is_whole() {
    let hints = hints(Held::Prompt {
        working: true,
        rows: true,
    });
    for width in 40..=120 {
        for fields in [
            full(),
            Fields {
                uncertain: 0,
                ..full()
            },
            Fields {
                owes: None,
                ..full()
            },
        ] {
            let top = first(&fields, room(width));
            let used = top.text.chars().count();
            assert!(used <= width, "{width}: {used} {}", top.text);
            if let Some(owes) = &fields.owes {
                assert!(
                    top.text.contains(&format!("owes: {owes}")),
                    "{width}: {}",
                    top.text
                );
            }
            if fields.uncertain > 0 {
                assert!(
                    top.text.contains("2 uncertain calls"),
                    "{width}: {}",
                    top.text
                );
            }
        }
        let bottom = second("writing", false, &hints, room(width));
        assert!(
            bottom.text.chars().count() <= width,
            "{width}: {}",
            bottom.text
        );
    }
}

#[test]
fn the_second_line_drops_whole_hints_from_the_right() {
    let all = hints(Held::Prompt {
        working: true,
        rows: true,
    });
    let line = second("writing", false, &all, room(200));
    assert_eq!(
        line.text,
        "╰─ » writing · ↓ agents · ctrl+t child · esc interrupt · ctrl+o output · ctrl+c clear, twice to exit · shift+tab mode"
    );
    for width in 12..120 {
        let line = second("writing", false, &all, room(width));
        for hint in &all {
            let text = hint.text();
            let shown = line.text.contains(&text);
            let starts = text.split(' ').next().unwrap_or_default();
            let begun = line.text.contains(&format!("· {starts}"));
            assert!(shown || !begun, "{width}: a hint was cut: {}", line.text);
        }
    }
}

#[test]
fn idle_has_no_interrupt_and_the_list_and_open_view_have_their_own_keys() {
    let idle = hints(Held::Prompt {
        working: false,
        rows: false,
    });
    assert!(idle.iter().all(|hint| hint.text() != "esc interrupt"));
    assert!(idle.iter().all(|hint| hint.text() != "↓ agents"));
    let list: Vec<String> = hints(Held::List).iter().map(|hint| hint.text()).collect();
    assert_eq!(
        list,
        ["↑↓ move", "enter open", "m mail", "x stop", "esc back"]
    );
    assert!(hints(Held::Open).iter().any(|hint| hint.text() == "x stop"));
}

#[test]
fn the_second_line_is_warned_while_something_is_owed() {
    let line = second("ended with work owed", true, &[], room(80));
    assert!(
        line.runs()
            .any(|run| run == (Tone::Warn, "» ended with work owed"))
    );
}

/// The plan's words go after the mode and before the model is cut.
#[test]
fn the_plan_is_after_the_model_and_outlasts_the_mode() {
    let fields = Fields {
        plan: true,
        ..full()
    };
    let at = |width| first(&fields, room(width)).text;
    assert!(
        at(200).starts_with("╭─ fable-5.2 · Using ChatGPT plan · fix/timeout-default · confirm")
    );
    let mut without_mode = 0;
    for width in 40..=200 {
        let line = at(width);
        let plan = line.contains("Using ChatGPT plan");
        assert!(plan || !line.contains("confirm"), "{width}: {line}");
        assert!(!plan || line.contains("fable-5.2"), "{width}: {line}");
        without_mode += usize::from(plan && !line.contains("confirm"));
    }
    assert!(without_mode > 0);
}

#[test]
fn a_window_never_reads_emptier_than_it_is() {
    for (used, window, want) in [
        (0, 1_050_000, Some(0)),
        (1, 1_050_000, Some(1)),
        (10_500, 1_050_000, Some(1)),
        (10_501, 1_050_000, Some(2)),
        (1_050_000, 1_050_000, Some(100)),
        (9_999_999, 1_050_000, Some(100)),
        (5, 0, None),
        (u64::MAX, 7, None),
    ] {
        assert_eq!(percent(used, window), want, "{used} of {window}");
    }
}

/// The pager's last row never wraps: a wrapped one scrolls the first line
/// off the screen. How to close it is the last hint to go.
#[test]
fn the_pagers_row_fits_and_keeps_how_to_close_it() {
    for width in 10..140 {
        let text = paged("help · rows 1–55 of 55", room(width)).text;
        assert!(text.chars().count() <= width, "{width}: {text}");
        assert!(width < 60 || text.contains("closes"), "{width}: {text}");
    }
    assert!(
        paged("help · rows 1–55 of 55", room(140))
            .text
            .ends_with("the top, the end")
    );
}
