//! Golden frames of the status box (#560): its lines at 100, 80 and 60
//! columns for idle, working, with agents, owing, with an uncertain call
//! and in confirm mode. `WRITFOLD_BLESS=1` rewrites them.
#[path = "fixtures/drafted.rs"]
mod drafted;
#[path = "status/limit.rs"]
mod limit;

use std::path::PathBuf;
use writfold_harness::event::Tree;
use writfold_harness_view::{
    layout::Room,
    line::Line,
    status::{self, Fields, Held},
    tape::{ascii_cells, cells, render_lines},
};

fn counted(changed: u64, ahead: u64, behind: u64) -> Tree {
    Tree::Counted {
        changed,
        ahead,
        behind,
    }
}

fn base() -> Fields {
    Fields {
        model: Some("fable-5.2".into()),
        folder: Some("~/work/harbor".into()),
        branch: Some("fix/timeout-default".into()),
        tree: counted(2, 1, 0),
        ctx: Some(18),
        session: Some("s-20261218".into()),
        ..Fields::default()
    }
}

/// Each state: its fields, what it is doing, whether something is owed
/// and who has the keys.
fn states() -> Vec<(&'static str, Fields, &'static str, bool, Held)> {
    let idle = Held::Prompt {
        working: false,
        rows: false,
    };
    let working = Held::Prompt {
        working: true,
        rows: false,
    };
    let rows = Held::Prompt {
        working: true,
        rows: true,
    };
    vec![
        ("idle", base(), "idle", false, idle),
        ("working", base(), "writing", false, working),
        (
            "agents",
            Fields {
                agents: Some(3),
                ..base()
            },
            "waiting on 2 spawns · 19.4k tokens",
            false,
            rows,
        ),
        (
            "owes",
            Fields {
                owes: Some("changelog-entry".into()),
                ..base()
            },
            "ended with work owed",
            true,
            idle,
        ),
        (
            "uncertain",
            Fields {
                uncertain: 2,
                ..base()
            },
            "idle",
            false,
            idle,
        ),
        (
            "confirm",
            Fields {
                mode: Some(writfold_harness::event::Mode::Confirm),
                ..base()
            },
            "idle",
            false,
            idle,
        ),
        ("list", base(), "idle", false, Held::List),
        (
            "stop",
            base(),
            "stop tester? Run(cargo test -p harbor timeout) is running",
            false,
            Held::Confirm,
        ),
        ("mail", base(), "mail to tester", false, Held::Mail),
        (
            "opened",
            base(),
            "tester · rows 1–10 of 10, following",
            false,
            Held::Open,
        ),
    ]
}

/// A session on the operator's plan with a cut due, apart for the same
/// reason as [`decision`].
fn planned() -> (&'static str, Fields, &'static str, bool, Held) {
    (
        "plan",
        Fields {
            plan: true,
            ..base()
        },
        "idle · a context cut is due",
        false,
        Held::Prompt {
            working: false,
            rows: false,
        },
    )
}

/// What the place line can say.
fn places() -> Vec<(&'static str, Fields)> {
    let at = |folder: &str, branch: Option<&str>, tree| Fields {
        folder: Some(folder.into()),
        branch: branch.map(str::to_owned),
        tree,
        ..base()
    };
    let gateway = "~/work/harbor-retry/crates/gateway";
    vec![
        ("clean", at("~/work/harbor", Some("main"), counted(0, 0, 0))),
        ("away", at("~/work/harbor", Some("main"), counted(7, 2, 1))),
        (
            "detached",
            at(
                "~/work/harbor",
                Some("detached at 4f2a91c"),
                counted(0, 0, 0),
            ),
        ),
        (
            "deep",
            at(gateway, Some("feature/retry-budget"), counted(1, 0, 0)),
        ),
        (
            "uncounted",
            at("~/work/monolith", Some("main"), Tree::Uncounted),
        ),
        ("asked", at("~/work/harbor", Some("main"), Tree::Unknown)),
        ("no_repository", at("~/notes", None, Tree::Unknown)),
        (
            "home",
            Fields {
                home: true,
                ..at("~", None, Tree::Unknown)
            },
        ),
    ]
}

/// The state of the decision box, apart so the table stays short.
fn decision() -> (&'static str, Fields, &'static str, bool, Held) {
    (
        "decide",
        base(),
        "tester asks to run a command",
        false,
        Held::Decide(writfold_harness_view::decide::Deciding::ALL),
    )
}

fn boxed(
    fields: &Fields,
    doing: &str,
    owed: bool,
    held: Held,
    (width, ascii): (usize, bool),
) -> Vec<Line> {
    let room = Room {
        draw: writfold_harness_view::markdown::Draw::Full,
        width,
        measure: if ascii { ascii_cells } else { cells },
    };
    vec![
        status::place(fields, room),
        status::facts(fields, room),
        status::doing(doing, owed, &status::hints(held), room),
    ]
}

fn frames(fields: &Fields, doing: &str, owed: bool, held: Held) -> String {
    let mut out = String::new();
    for (width, ascii) in [(100, false), (80, false), (60, false), (100, true)] {
        let title = if ascii {
            "ascii".to_owned()
        } else {
            width.to_string()
        };
        out.push_str(&format!("######## {title}\n"));
        let lines = boxed(fields, doing, owed, held, (width, ascii));
        out.push_str(&render_lines("status", &lines, ascii));
    }
    out
}

#[test]
fn every_state_paints_its_status_box() -> Result<(), Box<dyn std::error::Error>> {
    let bless = std::env::var_os("WRITFOLD_BLESS").is_some();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden_status");
    let idle = Held::Prompt {
        working: false,
        rows: false,
    };
    let places = (places().into_iter())
        .map(|(name, fields)| (format!("place_{name}"), fields, "idle", false, idle));
    let states = (states()
        .into_iter()
        .chain([planned(), decision(), limit::nearly()]))
    .map(|(name, fields, doing, owed, held)| (name.to_owned(), fields, doing, owed, held));
    for (name, fields, doing, owed, held) in states.chain(places) {
        let got = frames(&fields, doing, owed, held);
        let file = dir.join(format!("{name}.txt"));
        if bless {
            std::fs::write(&file, &got)?;
            continue;
        }
        let wanted = std::fs::read_to_string(&file)
            .map_err(|e| format!("{}: {e}; bless it", file.display()))?;
        assert!(
            wanted == got,
            "{name}: the box changed\n--- wanted\n{wanted}\n--- got\n{got}"
        );
    }
    Ok(())
}

/// The lists (#847) at 100 and 60 columns and in ASCII: the commands, the
/// commands under a filter, one with a row that is off, one past eight rows.
#[test]
fn the_lists_match_their_golden_frames() -> Result<(), Box<dyn std::error::Error>> {
    use writfold_harness_view::{
        list::{Around, List},
        models::{self, Models},
        slash::{Known, Menu, rows},
    };
    let model = |id: &str, window, efforts| models::Known {
        id: id.into(),
        window,
        efforts,
    };
    let models = Models {
        whole: false,
        allowed: Vec::new(),
        removed: Vec::new(),
        header: "models · enter chooses · esc closes".into(),
        all: vec![
            model(
                "one",
                Some(1_050_000),
                models::Efforts::Takes(&["low", "high"]),
            ),
            model("two", None, models::Efforts::Unknown),
        ],
        used: writfold_harness::event::ModelChoice {
            id: "one".into(),
            effort: Some("high".into()),
        },
    };
    let (sessions, declared, drafts) = (earlier(), declared(), drafted::drafted());
    let known = Known {
        drafts: &drafts,
        approvals: &[],
        models: &models,
        sessions: &sessions,
        declared: &declared,
        loaded: &["rust".to_owned()].into(),
    };
    let long = long();
    let around = Around {
        header: Some("sessions · enter resumes · esc closes"),
        more: "type to filter",
    };
    let mut got = String::new();
    for (width, ascii) in [(100, false), (60, false), (100, true)] {
        let room = Room {
            draw: writfold_harness_view::markdown::Draw::Full,
            width,
            measure: if ascii { ascii_cells } else { cells },
        };
        let menu = |typed: &str| {
            let (header, rows) = rows(typed, known);
            Menu::default().lines((&header, &rows), room)
        };
        let frames = [
            ("commands", menu("/")),
            ("filtered", menu("/lo")),
            ("models", menu("/model ")),
            ("sessions", menu("/resume ")),
            ("reports", menu("/reports ")),
            ("skills", menu("/skills ")),
            ("agents", menu("/agents ")),
            ("off row", List::default().lines(&long[..3], around, room)),
            (
                "past eight",
                List::on("10".into()).lines(&long, around, room),
            ),
        ];
        for (name, lines) in frames {
            got.push_str(&format!(
                "######## {width}{}\n",
                if ascii { " ascii" } else { "" }
            ));
            got.push_str(&render_lines(name, &lines, ascii));
        }
    }
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden_status/lists.txt");
    if std::env::var_os("WRITFOLD_BLESS").is_some() {
        std::fs::write(&file, &got)?;
    }
    assert_eq!(std::fs::read_to_string(&file)?, got);
    Ok(())
}

fn long() -> Vec<writfold_harness_view::list::Row> {
    let row = |n: usize| writfold_harness_view::list::Row {
        id: n.to_string(),
        label: format!("{n:>3}"),
        middle: "Restore the 5 ms default in src/config.rs".into(),
        right: "21 Dec 14:02".into(),
        off: (n == 1).then(|| "open in another terminal".to_owned()),
    };
    (1..=12).map(row).collect()
}

/// `/skills` and `/agents`: one skill the main agent holds, one of a long
/// path, one that cannot be loaded; one profile.
fn declared() -> writfold_harness_view::declared::Declared {
    use writfold_harness_view::declared::{Declared, Def};
    let def = |id: &str, file: &str, about: &str| Def {
        id: id.into(),
        file: file.into(),
        about: about.into(),
        ..Def::default()
    };
    Declared {
        skills: vec![
            Def {
                off: Some("defined twice: cannot be loaded".into()),
                ..def("release", ".writfold/skills/release.toml", "")
            },
            def(
                "review",
                "a-repository-with-a-long-name:.writfold/skills/review.toml",
                "91aa…0f3e",
            ),
            def("rust", ".writfold/skills/rust.toml", "5be1…c20a"),
        ],
        agents: vec![def(
            "reviewer",
            ".writfold/agents/reviewer.toml",
            "read, search · 20 requests · own tree",
        )],
    }
}

/// `/resume`'s frame: both off rows, and more than are shown.
fn earlier() -> writfold_harness_view::sessions::Sessions {
    use writfold_harness_view::sessions::{Session, Sessions};
    let row = |id: &str, prompts, first: Option<&str>, end: &str, off: Option<&str>| Session {
        id: id.into(),
        when: "21 Dec 14:02".into(),
        prompts,
        first: first.map(str::to_owned),
        end: end.into(),
        off: off.map(str::to_owned),
        program: id == "c41d07aa",
    };
    let mut all = vec![
        row(
            "7f3a9c04",
            14,
            Some("Restore the 5 ms default in src/config.rs"),
            "settled",
            None,
        ),
        row(
            "c41d07aa",
            3,
            Some("Why does the loader fall back to 50?"),
            "1 uncertain call",
            None,
        ),
        row("9d2f31b0", 0, None, "", Some("open in another terminal")),
        row(
            "55e0aa12",
            0,
            None,
            "",
            Some("the journal is damaged at line 41"),
        ),
    ];
    for at in 1..=6 {
        all.push(row(
            &format!("a09b120{at}"),
            1,
            Some("Add a test"),
            "interrupted",
            None,
        ));
    }
    Sessions {
        header: "sessions of this work tree · 12 older not listed · enter resumes · esc closes"
            .into(),
        all,
    }
}
