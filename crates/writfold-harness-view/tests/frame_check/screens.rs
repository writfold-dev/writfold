//! Walks every dedicated screen, modal box, menu, picker, and status bar
//! across widths 20..=200 in plain, ASCII, and wide measures (#1399).
#[path = "fixtures.rs"]
mod fixtures;

use super::{rooms, verify};
use std::collections::BTreeSet;
use writfold_harness::{
    event::{Mode, ModelChoice, View},
    id::AgentId,
};
use writfold_harness_view::{
    cells::Declared,
    effort::{self, Form},
    goal::{GoalBox, Stated},
    keyboard,
    list::{Around, List},
    login, markdown,
    modes::{self, Choosing, Here},
    open_box::OpenBox,
    openview,
    paths::{Files, Found, Word as PathWord},
    plan,
    scene::Scene,
    slash::{self, Menu},
    status::{self, Copying, Held, Hint, Picked, Pressed},
    usage::{self, Reading as UsageReading},
    words::{Known as WordsKnown, Listing, Span, Trigger},
    working::{self, Turn},
};

const EMPTY: Declared<'static> = Declared {
    keep: &[],
    tables: &[],
};

pub(super) fn walk_all(failures: &mut Vec<String>) -> usize {
    walk_status(failures)
        + walk_overlays(failures)
        + walk_boxes(failures)
        + walk_lists(failures)
        + walk_pickers(failures)
        + walk_chrome(failures)
}

fn walk_status(failures: &mut Vec<String>) -> usize {
    let base = fixtures::status_fields();
    let held = Held::Prompt {
        working: true,
        rows: true,
    };
    let hints = [
        Hint {
            pressed: &[Pressed::Close],
            keys: "esc",
            does: "back",
        },
        Hint {
            pressed: &[Pressed::Mode],
            keys: "S-TAB",
            does: "mode",
        },
        Hint {
            pressed: &[Pressed::Output],
            keys: "^O",
            does: "pager",
        },
    ];
    let place = vec!["login".to_owned(), "1–3 of 3".to_owned()];
    let keep_open = Declared {
        keep: &["OPEN"],
        tables: &[],
    };
    let keep_esc = Declared {
        keep: &["esc"],
        tables: &[],
    };
    let mut count = 0;
    for width in 20..=200 {
        for (mode, room) in rooms(width) {
            let rows = status::lines(&base, held, None, room, 40);
            verify(
                "status:open_working",
                mode,
                room,
                &rows,
                &keep_open,
                failures,
            );
            let short = status::lines(&base, held, None, room, 10);
            verify("status:short", mode, room, &short, &EMPTY, failures);
            let scr = status::screen_row((&hints, &[]), &place, None, room);
            verify("status:screen_row", mode, room, &[scr], &keep_esc, failures);
            let bx = status::box_row(&hints, room);
            verify("status:box_row", mode, room, &[bx], &EMPTY, failures);
            let pick = Picked {
                lines: 3,
                characters: 42,
            };
            let cp = status::copy_row(&Copying::Selecting(pick), ("  ", None), room);
            verify("status:copy_row", mode, room, &[cp], &EMPTY, failures);
            count += 5;
        }
    }
    count
}

fn walk_overlays(failures: &mut Vec<String>) -> usize {
    let login_page = fixtures::login_page();
    let modes_shown = fixtures::modes_shown();
    let choosing = Choosing::on(Mode::Flow);
    let here = Here {
        mode: Mode::Flow,
        ceiling: Mode::Open,
    };
    let plan_views = fixtures::plan_views();
    let plan_reading = plan::Reading::default();
    let plan_about = plan::About {
        goal: Some(("ship v0.6.0".into(), "in progress".into())),
        judged: Some("2m ago".into()),
        working: true,
        news: None,
        zone: 0,
    };
    let (usage_scene, usage_about) = fixtures::usage();
    let usage_reading = UsageReading::default();
    let mut count = 0;
    for width in 20..=200 {
        for (mode, room) in rooms(width) {
            let laid = login::screen(&login_page, 0, room, 24);
            verify("login", mode, room, &laid.rows, &EMPTY, failures);
            let ms = modes::screen(&choosing, &modes_shown, here, room, 30, None);
            verify("modes", mode, room, &ms.rows, &EMPTY, failures);
            for (tag, pv) in &plan_views {
                let pf = plan::screen(pv, &plan_reading, &plan_about, room, 28);
                verify(tag, mode, room, &pf.lines, &EMPTY, failures);
            }
            let us = usage::screen(&usage_reading, &usage_scene, &usage_about, room, 28, None);
            verify("usage", mode, room, &us, &EMPTY, failures);
            let crumb = openview::crumb(&usage_scene, AgentId::MAIN, room);
            verify("openview:crumb", mode, room, &[crumb], &EMPTY, failures);
            count += 7;
        }
    }
    count
}

fn walk_boxes(failures: &mut Vec<String>) -> usize {
    let mut offer = fixtures::offer();
    let open_free = OpenBox::new(false);
    let open_kept = OpenBox::new(true);
    let mut review = fixtures::review();
    let goal_box = GoalBox::new(
        Stated {
            words: "Finish the milestone cleanly".into(),
            until: Some("cargo test --workspace".into()),
            ..Stated::default()
        },
        false,
    );
    let mut choose_state =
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
                    does: vec![],
                },
            ],
        });
    choose_state.key(writfold_harness_view::choose::Key::Space);
    let mut count = 0;
    for width in 20..=200 {
        for (mode, room) in rooms(width) {
            let ob = offer.paint(room, 40, true);
            verify("offer_box", mode, room, &ob.lines, &EMPTY, failures);
            let op1 = open_free.paint(room, true);
            verify("open_box:free", mode, room, &op1.lines, &EMPTY, failures);
            let op2 = open_kept.paint(room, false);
            verify("open_box:kept", mode, room, &op2.lines, &EMPTY, failures);
            let rv = review.paint(room, 40, true);
            verify("review_box", mode, room, &rv.lines, &EMPTY, failures);
            let gb = goal_box.paint(room, true);
            verify("goal_box", mode, room, &gb.lines, &EMPTY, failures);
            let ch = choose_state.paint(room);
            verify("choose_box", mode, room, &ch, &EMPTY, failures);
            count += 6;
        }
    }
    count
}

fn walk_lists(failures: &mut Vec<String>) -> usize {
    let list = List::default();
    let rows = fixtures::list_rows();
    let around = Around {
        header: Some("commands · enter runs · esc closes"),
        more: "type to filter",
    };
    let menu = Menu::default();
    let model = fixtures::model();
    let used = ModelChoice {
        id: "gpt-6.3-astra".into(),
        effort: Some("medium".into()),
    };
    let mut count = 0;
    for width in 20..=200 {
        for (mode, room) in rooms(width) {
            let l = list.lines(&rows, around, room);
            verify("list", mode, room, &l, &EMPTY, failures);
            let ml = menu.lines(("commands · enter runs", &rows), room);
            verify("slash:lines", mode, room, &ml, &EMPTY, failures);
            let e1 = effort::lines(
                &model,
                (Some(&used), Some("medium")),
                Some(2),
                "",
                Form::Track,
                room,
            );
            verify("effort:track", mode, room, &e1, &EMPTY, failures);
            let e2 = effort::lines(
                &model,
                (Some(&used), Some("medium")),
                Some(2),
                "",
                Form::Words,
                room,
            );
            verify("effort:words", mode, room, &e2, &EMPTY, failures);
            count += 4;
        }
    }
    count
}

fn walk_pickers(failures: &mut Vec<String>) -> usize {
    let mut files = Files::default();
    files.now(Some(PathWord {
        at: 0,
        letters: "src".into(),
    }));
    files.found(Found {
        letters: "src".into(),
        folder: "crates/writfold-harness-view".into(),
        paths: vec![
            "crates/writfold-harness-view/src/cells.rs".into(),
            "crates/writfold-harness-view/src/status/".into(),
        ],
        all: 2,
        listing: false,
    });
    let declared = fixtures::skills_declared();
    let known = WordsKnown::of(declared.clone());
    let span = Span {
        trigger: Trigger::Slash,
        at: 0,
        end: 3,
    };
    let listing = Listing::open((span, false), "re", None, &known);
    let loaded = BTreeSet::new();
    let mut count = 0;
    for width in 20..=200 {
        for (mode, room) in rooms(width) {
            let fl = files.lines(room);
            verify("paths:files", mode, room, &fl, &EMPTY, failures);
            if let Some(wl) = &listing {
                let wlines = wl.lines(&declared, &loaded, room);
                verify("words:listing", mode, room, &wlines, &EMPTY, failures);
            }
            count += 2;
        }
    }
    count
}

fn walk_chrome(failures: &mut Vec<String>) -> usize {
    let mut scene = Scene::default();
    scene.apply(&View::AgentAdded {
        agent: AgentId::MAIN,
        parent: None,
        name: "main".into(),
    });
    let turn = Turn::began(&scene, 0, 0);
    let queued = vec![
        ("check the diff\tand continue".to_owned(), Vec::new()),
        ("second item".to_owned(), Vec::new()),
    ];
    let md_sample = "# Heading\n\n| Name | Status |\n|---|---|\n| alpha | ok |\n| beta界 | done |\n\n```rust\nlet x = 1;\n```\n";
    let mut count = 0;
    for width in 20..=200 {
        for (mode, room) in rooms(width) {
            let kr = keyboard::row(room);
            verify("keyboard:row", mode, room, &[kr], &EMPTY, failures);
            let wt = working::waiting(&queued, room);
            verify("working:waiting", mode, room, &wt, &EMPTY, failures);
            let wr = turn.rows(&scene, 5_000, (true, false), room);
            verify("working:rows", mode, room, &wr, &EMPTY, failures);
            let md: Vec<_> =
                markdown::rows(md_sample, markdown::Resume::default(), false, true, room)
                    .into_iter()
                    .map(|r| r.line)
                    .collect();
            verify("markdown", mode, room, &md, &EMPTY, failures);
            count += 4;
        }
    }
    let help = slash::help("0.6.0");
    verify(
        "slash:help",
        "plain",
        rooms(200)[0].1,
        &help,
        &EMPTY,
        failures,
    );
    count
}
