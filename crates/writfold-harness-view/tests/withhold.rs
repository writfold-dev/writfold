//! Transcript rendering test for withheld-text operator rows (`◆`, #1598).
use writfold_harness::{
    event::View,
    id::{AgentId, CallId},
    tool::{
        TextWithheld, WithheldEntry,
        withhold::{WITHHELD_SOURCE, withheld_payload},
    },
};
use writfold_harness_view::{
    cells::{Draw, Room},
    layout,
    scene::{BlockKind, Scene},
};

fn room() -> Room {
    Room {
        width: 100,
        measure: |_| 1,
        draw: Draw::Full,
    }
}

#[test]
fn withheld_text_renders_as_unfolded_host_block_with_names_chars_and_reason() {
    let notice = TextWithheld {
        status: 413,
        reason: "the provider answered 413: payload too large".into(),
        items: vec![
            WithheldEntry {
                label: "read big.log".into(),
                chars: 80_000,
            },
            WithheldEntry {
                label: "@dump.txt".into(),
                chars: 12_000,
            },
            WithheldEntry {
                label: "note (steer)".into(),
                chars: 400,
            },
            WithheldEntry {
                label: "run #4".into(),
                chars: 25_000,
            },
            WithheldEntry {
                label: "read tail.log".into(),
                chars: 9_000,
            },
        ],
        calls: vec![CallId(1), CallId(2), CallId(4), CallId(5)],
        resent: true,
    };

    let mut scene = Scene::default();
    scene.apply(&View::Injected {
        agent: AgentId::MAIN,
        source: WITHHELD_SOURCE.to_owned(),
        text: withheld_payload(&notice),
    });

    assert_eq!(scene.blocks.len(), 1);
    assert_eq!(scene.blocks[0].kind, BlockKind::Host);
    let rendered: Vec<String> = layout::lines(&scene.blocks[0], room())
        .into_iter()
        .map(|l| l.text)
        .collect();
    let joined = rendered.join("\n");
    assert!(
        joined.contains("◆ 5 items withheld: the provider answered 413: payload too large"),
        "{joined}"
    );
    // All 5 items + resend line are shown unfolded (> OUTPUT_ROWS=4).
    for needle in [
        "read big.log · 80000 chars",
        "@dump.txt · 12000 chars",
        "note (steer) · 400 chars",
        "run #4 · 25000 chars",
        "read tail.log · 9000 chars",
        "the request was sent once more without them",
    ] {
        assert!(joined.contains(needle), "missing {needle:?} in:\n{joined}");
    }
}
