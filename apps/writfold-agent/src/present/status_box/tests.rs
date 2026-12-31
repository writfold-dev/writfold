use super::*;
use crate::theme::cells;
use writfold_harness::event::{Compacted, Spent, View};

fn room(width: usize) -> Room {
    Room {
        draw: writfold_harness_view::cells::Draw::Full,
        width,
        measure: cells,
    }
}

fn started() -> Scene {
    let mut scene = Scene::default();
    scene.apply(&View::AgentAdded {
        agent: AgentId::MAIN,
        parent: None,
        name: "main".into(),
    });
    scene
}

fn texts(present: &Present, scene: &Scene, width: usize) -> [String; 3] {
    let lines = present.status(scene, None, 0, (room(width), 40));
    let text = |at: usize| lines.get(at).map(|line| line.text.clone());
    [0, 1, 2].map(|at| text(at).unwrap_or_default())
}

/// The branch and the context come from the session's views; 0% is said
/// exactly while a cut is due.
#[test]
fn the_line_follows_the_branch_and_the_context() {
    let agent = AgentId::MAIN;
    let mut scene = started();
    let mut present = Present::new(Fields::default(), cells);
    present.fields.model = Some("gpt-6-luna".into());
    present.cut_at = 180_000;
    let usage = |context| View::Usage {
        agent,
        spent: Spent::default(),
        context: Some(context),
    };
    let cut = View::Compacted {
        agent,
        cut: Compacted {
            asked: false,
            inside: false,
            dropped: 1,
            kept: 8,
            prompts: 0,
            rows: Vec::new(),
            summary: Err("none".into()),
            was: None,
            estimated: 0,
        },
    };
    let views = [
        View::Branch(Some("fix/a".into())),
        usage(46_800),
        usage(179_999),
        usage(180_000),
        cut,
    ];
    let want = [
        None,
        Some("CTX   74%"),
        Some("CTX !  1%"),
        Some("CTX !0% a cut is due"),
        None,
    ];
    for (view, want) in views.iter().zip(want) {
        scene.apply(view);
        let [_, second, third] = texts(&present, &scene, 119);
        assert!(second.starts_with("  fix/a "), "{second}");
        match want {
            Some(want) => assert!(second.contains(want), "{second}"),
            None => assert!(!second.contains("CTX"), "{second}"),
        }
        assert!(!third.contains("cut"), "{third}");
    }
}

/// What the session does is in the transcript, on the working line and on the
/// agents' rows: never on the status line. Neither a running command, nor an
/// owed step, nor the command of an agent a stop asks about.
#[test]
fn no_command_is_ever_on_the_line() {
    let mut scene = started();
    let command = format!("cargo test {}", "x".repeat(200));
    scene.apply(&View::AgentStatus {
        agent: AgentId::MAIN,
        status: format!("Run({command})"),
    });
    scene.apply(&View::CallStarted {
        agent: AgentId::MAIN,
        call: writfold_harness::id::CallId(1),
        tool: "Run".into(),
        subject: command,
    });
    scene.apply(&View::Owes {
        agent: AgentId::MAIN,
        what: Some("writfold kb gate run unit".into()),
    });
    let child = AgentId(1);
    scene.apply(&View::AgentAdded {
        agent: child,
        parent: Some(AgentId::MAIN),
        name: "tester".into(),
    });
    scene.apply(&View::AgentStatus {
        agent: child,
        status: "Run(cargo test -p harbor)".into(),
    });
    let mut present = Present::new(Fields::default(), cells);
    for confirm in [None, Some(child)] {
        present.picker.confirm = confirm.map(writfold_harness_view::picker::Item::Agent);
        for width in [40, 80, 119, 200] {
            let rows = texts(&present, &scene, width).join("\n");
            assert!(!rows.contains("Run("), "{width}: {rows}");
            assert!(!rows.contains("gate run"), "{width}: {rows}");
        }
    }
    let [_, _, third] = texts(&present, &scene, 119);
    assert_eq!(third, "  Stop tester?   ESC keep   y stop");
}

/// On a key the share follows the newest statement; a window with no share
/// or one that has ended gives none.
#[test]
fn what_is_left_of_a_stated_limit_is_on_the_line() {
    use writfold_harness::event::{Resets, Stated, Window};
    let mut scene = Scene::default();
    let mut present = Present::new(Fields::default(), cells);
    present.now = || 1_000;
    let mut said = |window: Window| {
        scene.apply(&View::Limits {
            agent: AgentId::MAIN,
            request: 1,
            stated: Stated {
                at: 1_000,
                windows: vec![window],
            },
        });
        texts(&present, &scene, 100)[0].clone()
    };
    let used = |used| Window {
        name: "primary".into(),
        length: Some(18_000),
        used: Some(used),
        ..Window::default()
    };
    assert!(said(used(4_000)).ends_with("5H    60%"));
    assert!(said(used(9_000)).ends_with("5H  ! 10%"));
    let ended = Window {
        resets: Some(Resets::At(1_000)),
        ..used(9_900)
    };
    assert!(!said(ended).contains('%'));
    let shareless = Window {
        name: "tokens".into(),
        resets: Some(Resets::After(60, "1m0s".into())),
        ..Window::default()
    };
    assert!(!said(shareless).contains('%'));
}

/// Screens are given one column less than the terminal; the line's widths
/// are the terminal's, so at 80 columns the mode still stands beside the
/// folder and at 79 under it.
#[test]
fn the_line_takes_its_form_from_the_terminals_width() {
    let mut scene = started();
    scene.apply(&View::Branch(Some("fix/a".into())));
    let mut present = Present::new(Fields::default(), cells);
    present.fields.place.folder = Some("~/kb".into());
    for (terminal, beside) in [(80, true), (79, false)] {
        let rows = texts(&present, &scene, terminal - 1);
        assert_eq!(rows[0].contains(" AUTO"), beside, "{terminal}: {rows:?}");
        for row in &rows {
            assert!(row.chars().count() < terminal, "{terminal}: {row}");
        }
    }
}

/// When an active child runs on another provider whose window is amber or red,
/// the status line names that provider (e.g. `kimi 5 h 6% left`, #1126).
#[test]
fn child_provider_amber_or_red_warning_appears_on_status_line() {
    use writfold_harness::children::Source as ChildSource;
    use writfold_harness::event::{ModelChoice, Window};
    let mut scene = started();
    scene.apply(&View::AgentAdded {
        agent: AgentId(1),
        parent: Some(AgentId::MAIN),
        name: "reviewer".into(),
    });
    scene.apply(&View::AgentStatus {
        agent: AgentId(1),
        status: "thinking".into(),
    });
    scene.apply(&View::AgentModel {
        agent: AgentId(1),
        choice: ModelChoice {
            id: "kimi/k3.1-pro".into(),
            effort: Some("high".into()),
        },
        source: ChildSource::Spawn,
    });
    let mut present = Present::new(Fields::default(), cells);
    present.now = || 1_000;
    // Green (80% left) on child provider: NOT shown on status line.
    present.providers.quotas.set_entry(
        "kimi",
        crate::usage::quotas::Entry {
            at: 1_000,
            asking: false,
            outcome: Some(crate::usage::quota::QuotaOutcome::Stated {
                windows: vec![Window {
                    name: "5 hours".into(),
                    length: Some(18_000),
                    used: Some(2_000),
                    ..Window::default()
                }],
                source: "as Kimi Code answered".into(),
                undocumented: true,
            }),
        },
    );
    let fine_line = texts(&present, &scene, 100)[0].clone();
    assert!(
        !fine_line.contains("kimi"),
        "green child should not warn: {fine_line}"
    );
    // Amber (6% left) on child provider: shown on status line with provider name!
    present.providers.quotas.set_entry(
        "kimi",
        crate::usage::quotas::Entry {
            at: 1_000,
            asking: false,
            outcome: Some(crate::usage::quota::QuotaOutcome::Stated {
                windows: vec![Window {
                    name: "5 hours".into(),
                    length: Some(18_000),
                    used: Some(9_400),
                    ..Window::default()
                }],
                source: "as Kimi Code answered".into(),
                undocumented: true,
            }),
        },
    );
    let warn_line = texts(&present, &scene, 100)[0].clone();
    assert!(
        warn_line.contains("kimi 5 h") && warn_line.contains("6%"),
        "expected child provider warning on status line: {warn_line}"
    );
}
