//! Golden frame tests for all picture transcript rows (`docs/design/picture-input.md`, #1577).
use std::path::PathBuf;
use writfold_harness::{
    event::{View, attached_view, taken_out_view},
    id::{AgentId, CallId},
    tool::{
        AttachedDetail, AttachedRow, Status, TakenOut,
        picture::{Kind, Picture, Why},
    },
};
use writfold_harness_view::{
    cells::{Draw, Room},
    layout,
    scene::Scene,
};

const MAIN: AgentId = AgentId::MAIN;

fn sample_pic(path: &str, w: u64, h: u64, bytes: u64, hex_prefix: &str) -> Picture {
    Picture {
        digest: format!("{hex_prefix}{}", "0".repeat(64 - hex_prefix.len())),
        kind: Kind::Png,
        bytes,
        width: w,
        height: h,
        path: path.to_owned(),
    }
}

fn render(scene: &Scene, width: usize) -> String {
    let room = Room {
        draw: Draw::Full,
        width,
        measure: |ch| if ch == '\t' { 4 } else { 1 },
    };
    let mut out = Vec::new();
    for block in &scene.blocks {
        for line in layout::lines(block, room) {
            out.push(line.text);
        }
    }
    out.join("\n") + "\n"
}

fn check_golden(name: &str, got: &str) -> Result<(), String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden_pictures")
        .join(format!("{name}.txt"));
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        let _ = std::fs::create_dir_all(path.parent().unwrap_or(std::path::Path::new(".")));
        std::fs::write(&path, got).map_err(|e| format!("write {}: {e}", path.display()))?;
        return Ok(());
    }
    let want = std::fs::read_to_string(&path)
        .map_err(|e| format!("missing golden {}: {e}", path.display()))?;
    assert_eq!(got, want, "golden mismatch in {}", path.display());
    Ok(())
}

#[test]
fn pick_and_look_rows_match_golden_frames() -> Result<(), String> {
    let mut pick = Scene::default();
    pick.apply(&attached_view(
        MAIN,
        &[AttachedRow {
            path: "docs/mock.png".into(),
            detail: AttachedDetail::Picture {
                picture: sample_pic("docs/mock.png", 1280, 800, 212 * 1024, "3f9a2c41d07e"),
                record: Some("ledger:s-1#4".into()),
            },
        }],
    ));
    let pick_text = render(&pick, 117);
    assert!(pick_text.contains(
        "picture \u{b7} PNG 1280\u{00d7}800 \u{b7} 212 KiB \u{b7} sha256:3f9a2c41d07e \u{b7} #4"
    ));
    check_golden("pick", &pick_text)?;

    let mut look = Scene::default();
    look.apply(&View::CallStarted {
        agent: MAIN,
        call: CallId(12),
        tool: "read".into(),
        subject: "target/retry.png".into(),
    });
    look.apply(&View::CallFinished {
        call: CallId(12),
        status: Status::Ok,
        trailer: "# coverage=unknown source=target/retry.png@worktree record=ledger:s-1#12".into(),
        did: Vec::new(),
        pictures: vec![sample_pic(
            "target/retry.png",
            960,
            540,
            48 * 1024,
            "b81e07f2c95a",
        )],
    });
    let look_text = render(&look, 117);
    assert!(look_text.contains(
        "picture \u{b7} PNG 960\u{00d7}540 \u{b7} 48 KiB \u{b7} sha256:b81e07f2c95a \u{b7} #12"
    ));
    check_golden("look", &look_text)
}

#[test]
fn taken_out_rows_match_golden_frames() -> Result<(), String> {
    let mut left = Scene::default();
    for taken in [
        TakenOut {
            why: Why::Refused,
            status: Some(400),
            paths: vec!["docs/mock.png".into(), "docs/old.png".into()],
            count: 2,
            kept: 0,
            resent: true,
        },
        TakenOut {
            why: Why::Failed,
            status: None,
            paths: vec!["docs/mock.png".into()],
            count: 1,
            kept: 0,
            resent: false,
        },
        TakenOut {
            why: Why::Room,
            status: None,
            paths: Vec::new(),
            count: 5,
            kept: 4,
            resent: false,
        },
        TakenOut {
            why: Why::Unknown,
            status: None,
            paths: vec!["docs/mock.png".into()],
            count: 1,
            kept: 0,
            resent: false,
        },
        TakenOut {
            why: Why::Missing,
            status: None,
            paths: vec!["docs/old.png".into()],
            count: 1,
            kept: 0,
            resent: false,
        },
    ] {
        left.apply(&taken_out_view(MAIN, &taken));
    }
    let left_text = render(&left, 117);
    assert!(!left_text.contains("left") && !left_text.contains("next: read"));
    check_golden("taken_out", &left_text)
}

#[test]
fn notsent_rows_match_golden_frames() -> Result<(), String> {
    let mut notsent = Scene::default();
    notsent.apply(&attached_view(
        MAIN,
        &[
            AttachedRow {
                path: "docs/mock.png".into(),
                detail: AttachedDetail::Picture {
                    picture: sample_pic("docs/mock.png", 1280, 800, 212 * 1024, "3f9a2c41d07e"),
                    record: Some("ledger:s-1#4".into()),
                },
            },
            AttachedRow {
                path: "docs/photo.jpg".into(),
                detail: AttachedDetail::PathOnly("an image, 640 KiB: only PNG is sent".into()),
            },
            AttachedRow {
                path: "docs/big.png".into(),
                detail: AttachedDetail::NotAttached(
                    "5.2 MiB, and a picture is at most 1 MiB".into(),
                ),
            },
            AttachedRow {
                path: "docs/tall.png".into(),
                detail: AttachedDetail::NotAttached(
                    "1280\u{00d7}9000, and a side is at most 4096".into(),
                ),
            },
        ],
    ));
    notsent.apply(&View::CallStarted {
        agent: MAIN,
        call: CallId(20),
        tool: "read".into(),
        subject: "docs/big.png".into(),
    });
    notsent.apply(&View::CallOutput {
        call: CallId(20),
        chunk: "\u{2717} 5.2 MiB, and a picture is at most 1 MiB".into(),
    });
    notsent.apply(&View::CallOutput {
        call: CallId(20),
        chunk: "next: write a smaller copy with a command, then read that".into(),
    });
    notsent.apply(&View::CallFinished {
        call: CallId(20),
        status: Status::Error,
        trailer: String::new(),
        did: Vec::new(),
        pictures: Vec::new(),
    });
    let notsent_text = render(&notsent, 117);
    assert!(notsent_text.contains("\u{2717} not attached:"));
    assert!(!notsent_text.contains("KB") && !notsent_text.contains("MB"));
    check_golden("notsent", &notsent_text)
}
