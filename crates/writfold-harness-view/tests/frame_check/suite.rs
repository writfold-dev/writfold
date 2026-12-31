//! Multi-palette `FrameAuditor` and semantic `.plate` golden tests (#1923).

use super::auditor::{
    AuditOptions, AuditViolation, audit_frame, audit_no_color_distinguishability,
};
use super::plate;
use super::tapes;
use writfold_harness::event::{Mode, Tree};
use writfold_harness_view::cells::{Declared, Draw, Room};
use writfold_harness_view::line::{Fill, Line, Tone};
use writfold_harness_view::status::{self, Fields, Held, News, Pay, Place, Share};
use writfold_harness_view::tape::{Session, cells};

const WIDTHS: [usize; 7] = [40, 60, 80, 96, 100, 117, 160];

fn room(width: usize) -> Room {
    Room {
        width,
        measure: cells,
        draw: Draw::Full,
    }
}

fn swiss_status_fields(mode: Mode, plan_left: u8, ctx_left: u8) -> Fields {
    Fields {
        place: Place {
            folder: Some("~/src/harbor".into()),
            home: false,
            branch: Some("fix/timeout-default".into()),
            tree: Tree::Counted {
                changed: 2,
                ahead: 0,
                behind: 0,
            },
            folders: 0,
        },
        mode,
        model: Some("gpt-6.3-astra".into()),
        effort: Some("medium".into()),
        plan: Some(Share {
            label: "weekly".into(),
            left: plan_left,
            instead: None,
            alone: false,
        }),
        context: Some(Share {
            label: "context".into(),
            left: ctx_left,
            instead: None,
            alone: false,
        }),
        news: News {
            pay: Some(Pay::Plan),
            ..News::default()
        },
        ..Fields::default()
    }
}

fn audit_tapes(violations: &mut Vec<AuditViolation>) -> usize {
    let mut audited = 0_usize;
    for (name, tape) in tapes::all() {
        let mut session = Session::default();
        for step in &tape {
            session.step(step);
        }
        for width in WIDTHS {
            session.scene.measure_anew();
            let shown = session.shown(room(width));
            let empty = Declared::default();
            audit_frame(
                &format!("tape:{name}:live"),
                width,
                cells,
                &shown.live,
                &empty,
                AuditOptions::default(),
                violations,
            );
            audited += 1;
            if let Some(boxed) = &shown.boxed {
                let opts = AuditOptions {
                    keycap_row: boxed.len().checked_sub(1),
                    ..AuditOptions::default()
                };
                audit_frame(
                    &format!("tape:{name}:box"),
                    width,
                    cells,
                    boxed,
                    &empty,
                    opts,
                    violations,
                );
                audited += 1;
            }
            audit_frame(
                &format!("tape:{name}:pager"),
                width,
                cells,
                &shown.pager,
                &empty,
                AuditOptions::default(),
                violations,
            );
            audited += 1;
        }
    }
    audited
}

fn audit_status_matrix(violations: &mut Vec<AuditViolation>) -> usize {
    let helds = [
        (
            "idle",
            Held::Prompt {
                working: false,
                rows: false,
            },
        ),
        (
            "working",
            Held::Prompt {
                working: true,
                rows: false,
            },
        ),
        (
            "agents",
            Held::Prompt {
                working: true,
                rows: true,
            },
        ),
        ("list", Held::List),
        ("mail", Held::Mail),
        ("pager", Held::Pager),
    ];
    let opts = AuditOptions {
        check_status_right_edge: true,
        keycap_row: Some(2),
        min_gutter_rows: true,
    };
    let mut audited = 0_usize;
    for mode in [Mode::Confirm, Mode::Auto, Mode::Flow, Mode::Open] {
        for (tag, plan, ctx) in [("fine", 38, 74), ("low", 12, 14), ("last", 4, 4)] {
            let fields = swiss_status_fields(mode, plan, ctx);
            for (hname, held) in helds {
                for width in WIDTHS {
                    let lines = status::lines(&fields, held, None, room(width), 40);
                    audit_frame(
                        &format!("status:{mode:?}:{tag}:{hname}"),
                        width,
                        cells,
                        &lines,
                        &Declared::default(),
                        opts,
                        violations,
                    );
                    audited += 1;
                }
            }
        }
    }
    audited
}

fn audit_slash_menu(violations: &mut Vec<AuditViolation>) -> usize {
    let models = writfold_harness_view::models::Models::default();
    let known = writfold_harness_view::slash::Known {
        approvals: &[],
        models: &models,
        sessions: &Default::default(),
        drafts: &Default::default(),
        declared: &Default::default(),
        loaded: &Default::default(),
    };
    let (header, rows) = writfold_harness_view::slash::rows("/", known);
    let menu = writfold_harness_view::slash::Menu::default();
    let mut audited = 0_usize;
    for width in [60_usize, 80, 100, 120] {
        let lines = menu.lines((&header, &rows), room(width));
        audit_frame(
            "slash:menu",
            width,
            cells,
            &lines,
            &Declared::default(),
            AuditOptions::default(),
            violations,
        );
        for line in &lines {
            for (tone, text) in plate::line_runs(line) {
                if text.starts_with('/') {
                    assert_eq!(tone, Tone::Accent, "slash command {text:?} must be Accent");
                }
            }
        }
        audited += 1;
    }
    audited
}

fn audit_choose_box(violations: &mut Vec<AuditViolation>) -> usize {
    let mut state =
        writfold_harness_view::choose::State::new(writfold_harness_view::choose::Spec {
            title: "Optional".into(),
            lead: "Writfold is installed. Add anything else?".into(),
            note: Some("None of these is needed to start.".into()),
            rows: vec![
                writfold_harness_view::choose::Row {
                    id: "plugin".into(),
                    label: "Claude Code plugin".into(),
                    says: "hooks and skills, so Claude Code works under a project's rules".into(),
                    does: vec![
                        writfold_harness_view::choose::Does {
                            label: "runs".into(),
                            text: "$ claude plugin marketplace add writfold-dev/writfold".into(),
                        },
                        writfold_harness_view::choose::Does {
                            label: "writes".into(),
                            text: "Claude Code's own records under ~/.claude".into(),
                        },
                    ],
                },
                writfold_harness_view::choose::Row {
                    id: "crawl".into(),
                    label: "The crawler".into(),
                    says: "fetches web pages into a snapshot store a KB can cite".into(),
                    does: vec![writfold_harness_view::choose::Does {
                        label: "writes".into(),
                        text: "~/.local/bin/writfold-crawl".into(),
                    }],
                },
            ],
        });
    state.key(writfold_harness_view::choose::Key::Space);
    let mut audited = 0_usize;
    for width in WIDTHS {
        let lines = state.paint(room(width));
        let opts = AuditOptions {
            keycap_row: lines.len().checked_sub(1),
            ..AuditOptions::default()
        };
        audit_frame(
            "choose:box",
            width,
            cells,
            &lines,
            &Declared::default(),
            opts,
            violations,
        );
        audited += 1;
    }
    audited
}

#[test]
fn frame_auditor_sweeps_dark_light_and_no_color_across_responsive_widths() {
    let mut violations = Vec::new();
    let audited = audit_tapes(&mut violations)
        + audit_status_matrix(&mut violations)
        + audit_slash_menu(&mut violations)
        + audit_choose_box(&mut violations);
    audit_no_color_distinguishability(cells, &mut violations);
    eprintln!(
        "FrameAuditor: audited {audited} frames × 3 palettes (Obsidian Dark, Cotton Paper Light, NO_COLOR) => {} violations",
        violations.len()
    );
    assert!(
        violations.is_empty(),
        "FrameAuditor found {} violation(s):\n{}",
        violations.len(),
        violations
            .iter()
            .take(25)
            .map(|v| format!(
                "- [{}] {} ({} w={}): {}",
                v.invariant, v.screen, v.palette, v.width, v.detail
            ))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

#[test]
fn semantic_plates_match_swiss_grid_goldens_without_unmapped_colours() -> Result<(), String> {
    assert_eq!(
        plate::encode_rgb_or_unmapped((0x12, 0x34, 0x56), plate::Palette::ObsidianDark),
        "!#123456"
    );
    assert_eq!(
        plate::encode_rgb_or_unmapped((0xF0, 0x5D, 0x3B), plate::Palette::ObsidianDark),
        "accent"
    );
    let idle = Held::Prompt {
        working: false,
        rows: false,
    };
    for (name, width, mode, plan, ctx) in [
        ("status_idle_119", 119_usize, Mode::Auto, 38_u8, 74_u8),
        ("status_open_119", 119, Mode::Open, 38, 74),
        ("status_low_80", 80, Mode::Confirm, 4, 14),
    ] {
        let lines = status::lines(
            &swiss_status_fields(mode, plan, ctx),
            idle,
            None,
            room(width),
            40,
        );
        plate::assert_plate(name, width, &lines)?;
    }
    let models = writfold_harness_view::models::Models::default();
    let known = writfold_harness_view::slash::Known {
        approvals: &[],
        models: &models,
        sessions: &Default::default(),
        drafts: &Default::default(),
        declared: &Default::default(),
        loaded: &Default::default(),
    };
    let (header, rows) = writfold_harness_view::slash::rows("/help", known);
    let menu_lines =
        writfold_harness_view::slash::Menu::default().lines((&header, &rows), room(80));
    plate::assert_plate("slash_menu_80", 80, &menu_lines)?;
    let mut session = Session::default();
    if let Some((_, tape)) = tapes::all()
        .into_iter()
        .find(|(n, _)| *n == "permission_box")
    {
        for step in &tape {
            session.step(step);
        }
        if let Some(boxed) = &session.shown(room(100)).boxed {
            plate::assert_plate("permission_box_100", 100, boxed)?;
        }
    }
    Ok(())
}

fn check_synthetic(inv: &'static str, width: usize, lines: &[Line], opts: AuditOptions) {
    let mut v = Vec::new();
    audit_frame(inv, width, cells, lines, &Declared::default(), opts, &mut v);
    assert!(v.iter().any(|x| x.invariant == inv), "missed {inv}: {v:?}");
}

#[test]
fn frame_auditor_catches_synthetic_violations_for_every_invariant() {
    check_synthetic(
        "INV-GRID",
        10,
        &[Line::new(Tone::Plain, "01234567890123")],
        AuditOptions::default(),
    );
    check_synthetic(
        "INV-CONTRAST",
        20,
        &[Line::new(Tone::Accent, "low contrast").filled(Fill::Added)],
        AuditOptions::default(),
    );
    check_synthetic(
        "INV-ALIGN",
        60,
        &[
            Line::new(
                Tone::Plain,
                "  ~/src/harbor                                   WK   38%",
            ),
            Line::new(
                Tone::Plain,
                "  main                                              CTX  74%",
            ),
        ],
        AuditOptions {
            check_status_right_edge: true,
            ..AuditOptions::default()
        },
    );
    check_synthetic(
        "INV-KEYCAP",
        40,
        &[Line::new(Tone::Plain, "  esc esc rewind   S-")],
        AuditOptions {
            keycap_row: Some(0),
            ..AuditOptions::default()
        },
    );
    check_synthetic(
        "INV-ACCENT",
        20,
        &[Line::new(Tone::ModeOpen, " AUTO ")],
        AuditOptions::default(),
    );
    check_synthetic(
        "INV-NO-COLOR",
        20,
        &[Line::new(Tone::Plain, "\x1b[31mred\x1b[0m")],
        AuditOptions::default(),
    );
}
