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
        folders: 0,
        effort: None,
        model: Some("fable-5.2".into()),
        plan: false,
        folder: Some("~/work/harbor".into()),
        home: false,
        branch: Some("fix/timeout-default".into()),
        tree: Tree::Counted {
            changed: 7,
            ahead: 2,
            behind: 1,
        },
        mode: Some(writfold_harness::event::Mode::Confirm),
        ctx: Some(18),
        agents: Some(3),
        left: None,
        owes: Some("gate unit".into()),
        uncertain: 2,
        session: Some("s-20261218".into()),
    }
}

#[test]
fn the_fields_are_in_one_order() {
    let line = facts(&full(), room(200));
    assert!(line.text.starts_with(
        "│  confirm · asks before every change · fable-5.2 · ctx 18% ▰▰▱▱▱▱▱▱ · 3 agents · owes: gate unit · 2 uncertain calls"
    ), "{}", line.text);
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
    assert_eq!(
        facts(&fields, room(80)).text,
        "│  auto · asks beyond the work tree · m"
    );
    let fields = Fields {
        uncertain: 1,
        ..fields
    };
    assert_eq!(
        facts(&fields, room(80)).text,
        "│  auto · asks beyond the work tree · m · 1 uncertain call"
    );
}

/// Narrow rule: the meter's cells go first, then the agent count, and
/// `owes` and `uncertain` stay.
#[test]
fn a_narrow_line_drops_in_the_designed_order() {
    let fields = full();
    let at = |width| facts(&fields, room(width)).text;
    assert!(at(130).contains("▰▰") && at(130).contains("3 agents"));
    let no_cells = at(112);
    assert!(
        no_cells.contains("3 agents") && !no_cells.contains('▰'),
        "{no_cells}"
    );
    let no_agents = at(104);
    assert!(
        no_agents.contains("ctx 18%") && !no_agents.contains("agents"),
        "{no_agents}"
    );
    for width in [70, 60, 52, 50] {
        let line = at(width);
        assert!(
            line.contains("owes: gate unit") && line.contains("2 uncertain calls"),
            "{width}: {line}"
        );
    }
}

fn places() -> Vec<Fields> {
    let counted = |changed, ahead, behind| Tree::Counted {
        changed,
        ahead,
        behind,
    };
    let mut out = Vec::new();
    for folder in ["~", "~/work/harbor", "/srv/a/very/long/way/down/gateway"] {
        for branch in [None, Some("main"), Some("feature/retry-budget-per-tenant")] {
            for tree in [
                Tree::Unknown,
                Tree::Uncounted,
                counted(0, 0, 0),
                counted(12, 3, 1),
            ] {
                out.push(Fields {
                    folder: Some(folder.into()),
                    home: folder == "~",
                    branch: branch.map(str::to_owned),
                    tree,
                    ..full()
                });
            }
        }
    }
    out
}

/// What each place says at a width, whole: the id, the upstream, the path,
/// the branch, the changes.
fn said(fields: &Fields, width: usize) -> [bool; 5] {
    let text = place(fields, room(width)).text;
    let has = |part: &str| text.contains(part);
    [
        has("s-20261218"),
        has("ahead 3"),
        fields.folder.as_deref().is_some_and(has),
        fields.branch.as_deref().is_some_and(has),
        has("changed") || has("clean") || has("not counted"),
    ]
}

#[test]
fn the_place_line_never_wraps_and_its_warning_is_never_dropped() {
    for fields in places() {
        for width in 20..=160 {
            let line = place(&fields, room(width));
            assert!(line.text.chars().count() <= width, "{width}: {}", line.text);
            let words = match (fields.home, &fields.branch) {
                (true, _) => "your home folder, not a project",
                (false, None) => "not a repository",
                (false, Some(_)) => continue,
            };
            let warned = line.runs().any(|run| run == (Tone::Warn, words));
            assert!(warned || width < 34, "{width}: {}", line.text);
        }
    }
}

/// A part shown whole at a width is shown whole at every greater one, and
/// the parts go in the designed order.
#[test]
fn the_place_line_drops_its_parts_in_order() {
    for fields in places() {
        let whole = said(&fields, 400);
        for width in 20..160 {
            let (here, wider) = (said(&fields, width), said(&fields, width + 1));
            for (now, then) in here.iter().zip(&wider) {
                assert!(!now || *then, "{width}: {fields:?}");
            }
            if fields.home || fields.branch.is_none() {
                continue;
            }
            for at in 1..4 {
                let gone = whole[at] && !here[at];
                assert!(
                    !gone || !here[at - 1],
                    "{width}: {}",
                    place(&fields, room(width)).text
                );
            }
        }
    }
}

#[test]
fn clean_is_said_only_when_it_is_known() {
    for fields in places() {
        let clean = place(&fields, room(200)).text.contains(" clean");
        let known = matches!(fields.tree, Tree::Counted { changed: 0, .. });
        let repository = !fields.home && fields.branch.is_some();
        assert_eq!(clean, known && repository, "{fields:?}");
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
            let top = facts(&fields, room(width));
            let used = top.text.chars().count();
            assert!(used <= width, "{width}: {used} {}", top.text);
            // The mode's name, what is owed and what is uncertain are never
            // dropped: a line they alone do not fit is cut at the edge.
            let least = facts(
                &Fields {
                    mode: fields.mode,
                    owes: fields.owes.clone(),
                    uncertain: fields.uncertain,
                    ..Fields::default()
                },
                room(200),
            );
            if width <= least.text.chars().count() {
                continue;
            }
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
        let bottom = doing("writing", false, &hints, room(width));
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
    let line = doing("writing", false, &all, room(200));
    assert_eq!(
        line.text,
        "╰─ » writing · ↓ agents · ctrl+t child · esc interrupt · ctrl+o output · ctrl+c clear, twice to exit · shift+tab mode"
    );
    for width in 12..120 {
        let line = doing("writing", false, &all, room(width));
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
    let line = doing("ended with work owed", true, &[], room(80));
    assert!(
        line.runs()
            .any(|run| run == (Tone::Warn, "» ended with work owed"))
    );
}

/// The way of paying gives way before the mode does (#1115).
#[test]
fn the_plan_is_after_the_model_and_gives_way_before_the_mode() {
    let fields = Fields {
        plan: true,
        ..full()
    };
    let at = |width| facts(&fields, room(width)).text;
    assert!(
        at(200)
            .starts_with("│  confirm · asks before every change · fable-5.2 · Using ChatGPT plan")
    );
    let mut without_plan = 0;
    for width in 40..=200 {
        let line = at(width);
        let plan = line.contains("Using ChatGPT plan");
        let mode = line.contains("confirm");
        assert!(!plan || mode, "{width}: {line}");
        assert!(!plan || line.contains("fable-5.2"), "{width}: {line}");
        without_plan += usize::from(mode && !plan);
    }
    assert!(without_plan > 0);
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

#[test]
fn a_set_effort_is_named_beside_the_model() {
    let room = room(200);
    let mut fields = full();
    assert!(!facts(&fields, room).text.contains("effort"));
    fields.effort = Some("low".into());
    let line = facts(&fields, room).text;
    assert!(line.contains("fable-5.2 · effort low"), "{line}");
}
