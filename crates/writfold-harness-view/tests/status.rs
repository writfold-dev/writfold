//! Golden frames of the status line (#560, #1380): its three rows in each
//! state at every width of the design, and in ASCII without colour.
//! `WRITFOLD_BLESS=1` rewrites them.
#[path = "fixtures/drafted.rs"]
mod drafted;
#[path = "status/laws.rs"]
mod laws;
#[path = "status/states.rs"]
mod states;

use std::path::PathBuf;
use writfold_harness_view::{
    layout::Room,
    markdown::Draw,
    status,
    tape::{ascii_cells, cells, render_lines},
};

/// The widths of the pictures and both sides of each edge.
const WIDTHS: [usize; 12] = [200, 160, 119, 117, 116, 96, 95, 80, 79, 60, 59, 40];

fn frames(state: &states::State) -> String {
    let mut out = String::new();
    let ascii = [119, 80, 60].map(|width| (width, true));
    for (width, ascii) in WIDTHS.map(|width| (width, false)).into_iter().chain(ascii) {
        let title = if ascii { " ascii" } else { "" };
        out.push_str(&format!("######## {width}{title}\n"));
        let room = Room {
            draw: if ascii { Draw::Marks } else { Draw::Full },
            width,
            measure: if ascii { ascii_cells } else { cells },
        };
        let lines = status::lines(&state.fields, state.held, state.asked, room);
        out.push_str(&render_lines("status", &lines, ascii));
    }
    out
}

#[test]
fn every_state_paints_its_status_line() -> Result<(), Box<dyn std::error::Error>> {
    let bless = std::env::var_os("WRITFOLD_BLESS").is_some();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden_status");
    for state in states::all() {
        let got = frames(&state);
        let file = dir.join(format!("{}.txt", state.name));
        if bless {
            std::fs::write(&file, &got)?;
            continue;
        }
        let wanted = std::fs::read_to_string(&file)
            .map_err(|e| format!("{}: {e}; bless it", file.display()))?;
        assert!(
            wanted == got,
            "{}: the line changed\n--- wanted\n{wanted}\n--- got\n{got}",
            state.name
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
            model("one", Some(1_050_000), &["low", "high"]),
            model("two", None, &[]),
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
            ("efforts", menu("/model one ")),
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
