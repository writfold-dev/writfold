//! The `/usage` screen (#961) against golden frames. `WRITFOLD_BLESS=1
//! cargo test -p writfold-harness-view --test usage` rewrites them; read the
//! frames against docs/design/usage.md before committing.
use std::path::PathBuf;
use writfold_harness::{
    event::{Spent, Used, View},
    id::AgentId,
};
use writfold_harness_view::{
    layout::Room,
    markdown::Draw,
    scene::Scene,
    tape::{ascii_cells, cells},
    usage::{self, About, Key, Reading, SignIn, Tab},
};

type Agent = (&'static str, u64, Option<u64>, [Option<u64>; 3]);

const MAIN: Agent = (
    "main",
    18,
    None,
    [Some(212_400), Some(180_100), Some(9_800)],
);
const REVIEWER: Agent = (
    "reviewer",
    7,
    Some(20),
    [Some(31_000), Some(24_200), Some(2_200)],
);
const SILENT: Agent = ("tester", 2, Some(20), [None, None, None]);

fn scene(agents: &[Agent]) -> Scene {
    let mut scene = Scene::default();
    for (at, (name, requests, granted, [input, cached, output])) in (0..).zip(agents) {
        let agent = AgentId(at);
        scene.apply(&View::AgentAdded {
            agent,
            parent: (at > 0).then_some(AgentId::MAIN),
            name: (*name).into(),
        });
        let used = Used {
            total: None,
            input: *input,
            cached: *cached,
            output: *output,
        };
        scene.apply(&View::Usage {
            agent,
            spent: Spent {
                requests: *requests,
                granted: *granted,
                used,
            },
            context: (at == 0).then_some(41_200),
        });
    }
    scene
}

fn about() -> About {
    About {
        model: Some("gpt-6.3-astra".into()),
        window: Some(1_050_000),
        cut_at: 120_000,
        sign_in: Some(SignIn::Plan {
            page: "https://chatgpt.com/settings/usage".into(),
        }),
        refused: None,
        unrecorded: None,
    }
}

/// The screen at `width` and `height` after `keys`, as it is read.
fn frame(
    (scene, about): (&Scene, &About),
    (width, height, ascii): (usize, usize, bool),
    keys: &[Key],
) -> String {
    let room = Room {
        width,
        measure: if ascii { ascii_cells } else { cells },
        draw: Draw::Full,
    };
    let mut reading = Reading::default();
    for key in keys {
        let rows = usage::body(Tab::Session, scene, about, room).len();
        reading.key(*key, rows, usage::page(height));
    }
    let how = if ascii { " ascii" } else { "" };
    let mut out = format!("######## {width}x{height}{how}\n");
    for line in usage::screen(&reading, scene, about, room, height) {
        let text = if ascii {
            writfold_harness_view::glyph::plain_text(&line.text)
        } else {
            line.text.clone()
        };
        out.push_str(text.trim_end());
        out.push('\n');
    }
    out
}

/// Every frame, by the name of its file.
fn all() -> Vec<(&'static str, String)> {
    let two = scene(&[MAIN, REVIEWER]);
    let silent = scene(&[MAIN, REVIEWER, SILENT]);
    let refused = About {
        refused: Some((
            "main".into(),
            19,
            "your ChatGPT plan's limit, or the one set for Writfold, is reached".into(),
        )),
        ..about()
    };
    let many = scene(&[
        MAIN,
        REVIEWER,
        SILENT,
        ("docs", 4, Some(20), [Some(18_000), Some(9_000), Some(700)]),
        ("build", 3, Some(20), [Some(9_100), Some(2_000), Some(410)]),
    ]);
    let key = About {
        sign_in: Some(SignIn::Key),
        cut_at: 0,
        ..about()
    };
    let none = Scene::default();
    let short = |keys: &[Key]| frame((&many, &about()), (100, 16, false), keys);
    vec![
        (
            "usage_session",
            [
                frame((&two, &about()), (100, 24, false), &[]),
                frame((&two, &about()), (60, 24, false), &[]),
                frame((&two, &about()), (100, 24, true), &[]),
                frame((&two, &about()), (40, 24, false), &[]),
            ]
            .concat(),
        ),
        (
            "usage_no_request",
            [
                frame((&none, &about()), (100, 24, false), &[]),
                frame((&none, &key), (60, 24, false), &[]),
            ]
            .concat(),
        ),
        (
            "usage_not_reported",
            [
                frame((&silent, &about()), (100, 24, false), &[]),
                frame((&silent, &about()), (60, 24, false), &[]),
                frame((&silent, &about()), (44, 24, false), &[]),
            ]
            .concat(),
        ),
        (
            "usage_refused",
            [
                frame((&two, &refused), (100, 24, false), &[]),
                frame((&two, &refused), (60, 24, false), &[]),
                frame((&two, &refused), (100, 24, true), &[]),
            ]
            .concat(),
        ),
        (
            "usage_short",
            [
                short(&[]),
                short(&[Key::Down]),
                short(&[Key::Bottom]),
                frame((&many, &about()), (44, 16, false), &[Key::Down]),
            ]
            .concat(),
        ),
    ]
}

#[test]
fn the_screen_matches_its_golden_frames() -> Result<(), Box<dyn std::error::Error>> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden_usage");
    for (name, got) in all() {
        let file = dir.join(format!("{name}.txt"));
        if std::env::var_os("WRITFOLD_BLESS").is_some() {
            std::fs::create_dir_all(&dir)?;
            std::fs::write(&file, &got)?;
        }
        let wanted = std::fs::read_to_string(&file)
            .map_err(|e| format!("{}: {e}; bless it", file.display()))?;
        assert_eq!(wanted, got, "{name}");
    }
    Ok(())
}

/// A record of use that could not be written is said, with the reason.
#[test]
fn a_record_that_cannot_be_written_is_said() {
    let about = About {
        unrecorded: Some("Permission denied (os error 13)".into()),
        ..about()
    };
    let room = Room {
        width: 100,
        measure: cells,
        draw: Draw::Full,
    };
    let rows = usage::body(Tab::Session, &Scene::default(), &about, room);
    let said = rows
        .iter()
        .any(|row| row.text.trim() == "days  not recorded: Permission denied (os error 13)");
    assert!(said);
}
