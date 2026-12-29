use super::*;
use crate::cells::{Draw, cells};
use writfold_domain::plan_view::{
    Closed, Gate, How, Index, Plan, PlanView, Ran, Shape, State, Step, Template,
};

fn measure(letter: char) -> usize {
    usize::from(!letter.is_control())
}

fn room(width: usize) -> Room {
    Room {
        width,
        measure,
        draw: Draw::Full,
    }
}

fn gate(id: &str, state: State) -> Gate {
    let ran = matches!(state, State::Satisfied | State::Failed).then(|| Ran {
        argv: vec!["make".into(), "check".into()],
        exit: Some(if state == State::Failed { 2 } else { 0 }),
        ending: "exit".into(),
        duration_ms: 41_000,
        recorded: "2026-11-11T13:48:00Z".into(),
    });
    Gate {
        id: id.into(),
        state,
        met: matches!(state, State::Satisfied | State::Attested | State::Waived),
        evidence: ran.as_ref().map(|_| format!("runs/r/gates/{id}-1.json")),
        ran,
        at_close: None,
        covered: None,
        delivery: None,
        said: id == "review",
    }
}

fn step(name: &str, how: How, gates: Vec<Gate>) -> Step {
    Step {
        path: name.into(),
        name: name.into(),
        depth: 0,
        how,
        stale: false,
        gates,
        premises: Vec::new(),
        rounds: None,
        round: None,
        superseded: false,
        flags: Vec::new(),
        next: None,
        record: String::new(),
    }
}

fn done() -> How {
    How::Done {
        closed: Closed::Passed,
        recorded: "2026-11-11T13:41:00Z".into(),
    }
}

fn skipped() -> How {
    How::Skipped {
        reason: "no interface changes".into(),
        by: "you".into(),
        recorded: "2026-11-11T11:20:00Z".into(),
    }
}

/// The plan of the mocks: at its fourth step of seven.
fn change() -> PlanView {
    let mut review = step(
        "review",
        How::Current,
        vec![gate("unit", State::Satisfied), gate("review", State::Open)],
    );
    review.next = Some("writfold kb gate attest review --statement TEXT --by WHO".into());
    let later = |name: &str, id: &str| step(name, How::Later, vec![gate(id, State::Later)]);
    let steps = vec![
        step(
            "research",
            done(),
            vec![gate("backfilled", State::Satisfied)],
        ),
        step("design", skipped(), Vec::new()),
        step(
            "implement",
            done(),
            vec![
                gate("unit", State::Satisfied),
                gate("quality", State::Satisfied),
            ],
        ),
        review,
        later("docs", "prose"),
        later("deliver", "ci-green"),
        later("reflect", "reflected"),
    ];
    viewed(Plan {
        templates: vec!["change".into()],
        word: "incomplete".into(),
        judged: true,
        steps,
        counts: Default::default(),
        notes: Vec::new(),
        invalid: Vec::new(),
    })
}

fn viewed(plan: Plan) -> PlanView {
    PlanView {
        run: "run-1".into(),
        shape: Shape::Plan(Box::new(plan)),
        index: Index::Current,
    }
}

fn about() -> About {
    About {
        goal: Some((
            "retry gives up after a budget, with its docs".into(),
            "requests 212 left".into(),
        )),
        judged: Some("14:02:07".into()),
        ..About::default()
    }
}

fn drawn(view: &PlanView, width: usize, height: usize) -> Vec<String> {
    let frame = screen(view, &Reading::default(), &about(), room(width), height);
    frame.lines.into_iter().map(|l| l.text).collect()
}

fn row<'a>(rows: &'a [String], has: &str) -> &'a str {
    (rows.iter().find(|r| r.contains(has))).map_or("", String::as_str)
}

#[test]
fn the_spine_at_120_columns() {
    let rows = drawn(&change(), 120, 30);
    assert_eq!(rows.len(), 30);
    assert!(rows[0].starts_with("  PLAN  change") && rows[0].ends_with("step 4 of 7"));
    assert!(rows[3].starts_with("  goal  retry gives up") && rows[3].ends_with("212 left"));
    assert_eq!(
        row(&rows, "research"),
        "  ✓  1  research               passed        ✓ backfilled"
    );
    assert_eq!(
        row(&rows, "design"),
        "  –  2  design                 skipped       “no interface changes” · by you"
    );
    // The band of the current row runs as far as the rules do.
    let current = row(&rows, "review  ");
    assert_eq!(current.chars().count(), rows[1].chars().count());
    assert_eq!(
        current.trim_end(),
        "▸ ●  4  review                 current       owes 1 of 2 gates"
    );
    assert_eq!(
        row(&rows, "✓ unit         "),
        "  │     ✓ unit         satisfied             make check · exit 0 · 41 s · 13:48"
    );
    assert!(row(&rows, "○ review").ends_with("no statement yet"));
    assert!(
        row(&rows, "next:").ends_with("writfold kb gate attest review --statement TEXT --by WHO")
    );
    assert!(row(&rows, " 5  docs").ends_with("· prose"));
    // The spine is whole up to the current step and broken after it.
    let at = |name: &str| rows.iter().position(|r| r.contains(name)).unwrap_or(0);
    assert_eq!(rows[at(" 1  research") + 1], "  │");
    assert_eq!(rows[at(" 5  docs") + 1], "  ┆");
    let last = rows.last().map(String::as_str).unwrap_or_default();
    assert!(
        last.contains("esc back")
            && last.ends_with("judged 14:02:07")
            // It ends where `step 4 of 7` does.
            && last.chars().count() == rows[0].chars().count(),
        "{last}"
    );
}

#[test]
fn narrower_screens_drop_air_and_keep_every_state() {
    for width in [80, 60] {
        let rows = drawn(&change(), width, 30);
        for word in ["passed", "skipped", "current", "later", "satisfied", "open"] {
            assert!(rows.iter().any(|r| r.contains(word)), "{width} {word}");
        }
    }
    assert!(!drawn(&change(), 60, 30).iter().any(|r| r == "  │"));
    assert!(
        row(&drawn(&change(), 60, 30), "implement").contains("2 gates")
            || row(&drawn(&change(), 60, 30), "implement").contains("✓ quality")
    );
}

#[test]
fn at_160_columns_the_step_stands_beside_the_spine() {
    let rows = drawn(&change(), 160, 30);
    let head = row(&rows, "after implement");
    assert!(
        head.find('│')
            .is_some_and(|_| head.contains("closed 13:41")),
        "{head}"
    );
    assert!(row(&rows, "research").contains("│   review   current   step 4 of 7"));
    assert!(
        rows.iter()
            .any(|r| r.contains("after it  docs, deliver, reflect"))
    );
    assert!(
        rows.iter()
            .any(|r| r.contains("runs/r/gates/") || r.contains("satisfied"))
    );
}

/// A long plan folds what is far and keeps what matters.
#[test]
fn a_long_plan_folds_and_never_the_current_or_a_stale_step() {
    let mut steps: Vec<Step> = (0..25)
        .map(|n| {
            let how = match n {
                0..15 => done(),
                15 => How::Current,
                _ => How::Later,
            };
            step(
                &format!("s{}", n + 1),
                how,
                vec![gate("unit", State::Satisfied)],
            )
        })
        .collect();
    steps[8].stale = true;
    let Shape::Plan(mut plan) = change().shape else {
        return;
    };
    plan.steps = steps;
    let rows = drawn(&viewed(*plan), 120, 20);
    assert_eq!(rows.len(), 20);
    for kept in ["! ", " s9 ", " s15", " s16", " s17"] {
        assert!(rows.iter().any(|r| r.contains(kept)), "{kept}: {rows:#?}");
    }
    assert!(
        rows.iter()
            .any(|r| r.contains("1–8") && r.contains("8 closed"))
    );
    let last = rows.last().map(String::as_str).unwrap_or_default();
    assert!(last.contains("folded"), "{last}");
}

fn shapes() -> Vec<PlanView> {
    let other = |shape| PlanView {
        run: String::new(),
        shape,
        index: Index::Behind(3),
    };
    let template = Template {
        name: "change".into(),
        description: "a change of the code".into(),
        steps: vec!["research".into(), "design".into()],
        source: ".writfold/plans/change.toml".into(),
        file: "/kb/.writfold/plans/change.toml".into(),
    };
    vec![
        change(),
        other(Shape::NoRun),
        other(Shape::NoPlan {
            templates: vec![template.clone()],
            unreadable: vec![".writfold/plans/bad.toml".into()],
        }),
        other(Shape::NoPlan {
            templates: Vec::new(),
            unreadable: vec![".writfold/plans/bad.toml".into(); 3],
        }),
        other(Shape::Unreadable {
            why: "two orders".into(),
        }),
    ]
}

/// A terminal without UTF-8 writes some glyphs as more than one cell.
fn plain(letter: char) -> usize {
    crate::glyph::mapped_cells(letter).unwrap_or_else(|| measure(letter))
}

#[test]
fn no_row_is_wider_than_the_screen_at_any_size() {
    for measure in [measure as crate::cells::Measure, plain] {
        for view in shapes() {
            for width in 20..=200 {
                for height in [6, 12, 40] {
                    let room = Room {
                        measure,
                        ..room(width)
                    };
                    let frame = screen(&view, &Reading::default(), &about(), room, height);
                    assert!(frame.lines.len() <= height);
                    for line in &frame.lines {
                        let wide = cells(&line.text, measure);
                        assert!(wide <= width, "{width}x{height}: {}", line.text);
                    }
                }
            }
        }
    }
}

#[test]
fn text_from_a_file_cannot_move_the_terminal() {
    let mut view = change();
    if let Shape::Plan(plan) = &mut view.shape {
        plan.steps[1].name = "\u{1b}[2Jx".into();
        plan.templates = vec!["\u{7}".into()];
    }
    assert!(
        drawn(&view, 120, 30)
            .iter()
            .all(|r| !r.chars().any(char::is_control))
    );
}

#[test]
fn the_last_row_says_how_old_the_index_is_and_that_a_turn_runs() {
    let mut view = change();
    view.index = Index::Behind(3);
    for width in [60, 80, 120, 200] {
        let last = drawn(&view, width, 20).pop().unwrap_or_default();
        assert!(last.contains("3 files behind"), "{width}: {last}");
    }
    view.index = Index::Unread;
    let last = drawn(&view, 80, 20).pop().unwrap_or_default();
    assert!(last.contains("index busy"), "{last}");
    let working = About {
        working: true,
        ..about()
    };
    let frame = screen(&change(), &Reading::default(), &working, room(110), 20);
    let last = frame.lines.last().map_or("", |l| l.text.as_str());
    assert!(last.contains("working"), "{last}");
}

/// The keys move over what was drawn, open it and name records; none
/// changes a plan.
#[test]
fn keys_move_open_and_name_the_record() {
    let mut view = change();
    if let Shape::Plan(plan) = &mut view.shape {
        for (n, step) in plan.steps.iter_mut().enumerate() {
            step.record = format!("runs/r/plan/{n}.json");
        }
    }
    let mut reading = Reading::default();
    let press = |reading: &mut Reading, pressed: Key| {
        let frame = screen(&view, reading, &about(), room(120), 40);
        let action = key(&view, reading, &frame, pressed, 10);
        (action, cursor(&view, reading))
    };
    assert_eq!(press(&mut reading, Key::Up).1, Some(Item::Step(2)));
    // A closed step opens first, then shows its record.
    assert_eq!(press(&mut reading, Key::Enter).0, Action::Stay);
    assert_eq!(
        press(&mut reading, Key::Enter).0,
        Action::Record("runs/r/plan/2.json".into())
    );
    assert_eq!(press(&mut reading, Key::Down).1, Some(Item::Gate(2, 0)));
    assert_eq!(
        press(&mut reading, Key::Enter).0,
        Action::Record("runs/r/gates/unit-1.json".into())
    );
    assert_eq!(press(&mut reading, Key::Current).1, Some(Item::Step(3)));
    assert_eq!(press(&mut reading, Key::Bottom).1, Some(Item::Step(6)));
    assert_eq!(press(&mut reading, Key::Top).1, Some(Item::Step(0)));
}

#[test]
fn a_plan_that_cannot_be_read_is_named_and_is_not_no_plan() {
    let template = Template {
        name: "change".into(),
        description: String::new(),
        steps: vec!["research".into()],
        source: ".writfold/plans/change.toml".into(),
        file: "/kb/.writfold/plans/change.toml".into(),
    };
    for templates in [Vec::new(), vec![template]] {
        let none = templates.is_empty();
        let view = PlanView {
            run: String::new(),
            shape: Shape::NoPlan {
                templates,
                unreadable: vec![".writfold/plans/bad.toml".into()],
            },
            index: Index::Current,
        };
        let frame = screen(&view, &Reading::default(), &about(), room(100), 30);
        let rows: Vec<&str> = frame.lines.iter().map(|l| l.text.trim_end()).collect();
        let all = rows.join("\n");
        assert!(
            all.contains("✗ 1 plan cannot be read: .writfold/plans/bad.toml"),
            "{all}"
        );
        assert!(all.contains("next: writfold kb lint"), "{all}");
        assert!(!all.contains("No plan is defined"), "{all}");
        assert_eq!(all.contains("change"), !none, "{all}");
        let last = rows.last().copied().unwrap_or_default();
        assert!(last.ends_with("1 plan cannot be read"), "{last}");
        assert!(!last.contains("0 plans"), "{last}");
    }
}
