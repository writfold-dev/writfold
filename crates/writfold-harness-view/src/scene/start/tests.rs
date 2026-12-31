use super::*;
use crate::layout::{expanded, lines};
use crate::scene::{BlockKind, Scene};
use writfold_harness::{event::View, id::AgentId};

const PACKET: &str = "Writfold KB brief\n\
kb . KB-wide brief: 0 project(s)\n\
run run-1 [open] Harness session (checkpoint 2026-12-21T22:23:23Z) @runs/run-1/checkpoint.md:2\n\
  note: started by writfold-agent @runs/run-1/checkpoint.md:4\n\
# note: no project matched\n\
# coverage=partial records=3/3 shown=2 q=5f\n\
\n\
Current run (`writfold kb resume --packet`):\n\
run run-1 [open] Harness session @runs/run-1/manifest.json:8 !current\n\
  field: mode=authoring @runs/run-1/manifest.json:6\n\
checkpoint 2026-12-21T22:23:23Z entry 1 of 1 @runs/run-1/checkpoint.md:2\n\
  note: started by writfold-agent @runs/run-1/checkpoint.md:4\n\
# note: selected by named run: run-1 is current here\n\
# note: policy: none configured (continuity only)\n\
# coverage=complete records=3/3 shown=2 omitted=0 q=b5\n";

fn one(_: char) -> usize {
    1
}

fn room() -> Room {
    Room {
        draw: crate::cells::Draw::Full,
        width: 100,
        measure: one,
    }
}

fn scene() -> Scene {
    let mut scene = Scene::default();
    scene.apply(&View::Injected {
        agent: AgentId::MAIN,
        source: SOURCE.into(),
        text: PACKET.into(),
    });
    scene
}

fn texts(rows: &[Line]) -> String {
    rows.iter()
        .map(|l| l.text.clone())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_fresh_start_shows_guidance_and_names_what_was_left_out() {
    let scene = scene();
    let block = &scene.blocks[0];
    assert_eq!(block.kind, BlockKind::Host);
    let shown = texts(&lines(block, room()));
    assert!(shown.starts_with("◆ Session(start)"), "{shown}");
    assert!(shown.contains(FIRST_START_ROW), "{shown}");
    assert!(!shown.contains("run: Harness session"), "{shown}");
    assert!(!shown.contains("last note:"), "{shown}");
    assert!(shown.contains("no policy configured"), "{shown}");
    assert!(
        shown.ends_with("3/3 records · no asset names this repository"),
        "{shown}"
    );
    assert!(!shown.contains("partial ·"), "{shown}");
    assert!(
        !shown.contains("coverage=") && !shown.contains("q=b5"),
        "{shown}"
    );
}

#[test]
fn a_long_last_note_caps_at_three_rows_with_age_and_head_moved_while_pager_shows_all() {
    let long_note = (1..=60)
        .map(|i| format!("word{i}"))
        .collect::<Vec<_>>()
        .join(" ");
    let packet = format!(
        "Writfold KB brief\n\
# coverage=complete records=4/4 shown=4 q=1a\n\
\n\
Current run (`writfold kb resume --packet`):\n\
run run-2 [open] Fix timeout default @runs/run-2/manifest.json:8 !current\n\
  field: head=1111111 @runs/run-2/manifest.json:7\n\
checkpoint 2026-12-21T20:00:00Z entry 3 of 3 @runs/run-2/checkpoint.md:2\n\
  note: {long_note} @runs/run-2/checkpoint.md:4\n\
# coverage=complete records=4/4 shown=4 omitted=0 q=2b\n"
    );
    let mut scene = Scene::default();
    // 2 hours after 2026-12-21T20:00:00Z.
    scene.start_meta.now = parse_rfc3339_utc("2026-12-21T22:00:00Z");
    scene.start_meta.head = Some("2222222".to_owned());
    scene.apply(&View::Injected {
        agent: AgentId::MAIN,
        source: SOURCE.into(),
        text: packet,
    });
    let block = &scene.blocks[0];
    for width in [80, 60] {
        let r = Room {
            draw: crate::cells::Draw::Full,
            width,
            measure: one,
        };
        let shown = texts(&lines(block, r));
        assert!(shown.contains("run: Fix timeout default"), "{shown}");
        assert!(
            shown.contains("last note (2 h ago · HEAD has moved since):"),
            "{shown}"
        );
        assert!(shown.contains("more rows · /kb to read it"), "{shown}");
        assert!(shown.ends_with("complete · 4/4 records"), "{shown}");
        // Pager shows the full note without folding.
        let pager = texts(&expanded(block, r));
        assert!(pager.contains("word60"), "{pager}");
        assert!(!pager.contains("/kb to read it"), "{pager}");
    }
}

#[test]
fn the_pager_shows_the_machine_rows_unchanged() {
    let scene = scene();
    let shown = texts(&expanded(&scene.blocks[0], room()));
    assert!(
        shown.contains("# coverage=partial records=3/3 shown=2 q=5f"),
        "{shown}"
    );
    assert!(
        shown.contains("# note: policy: none configured (continuity only)"),
        "{shown}"
    );
}

#[test]
fn a_packet_without_a_trailer_is_shown_as_it_is() {
    let mut scene = Scene::default();
    scene.apply(&View::Injected {
        agent: AgentId::MAIN,
        source: SOURCE.into(),
        text: "one\ntwo".into(),
    });
    assert_eq!(scene.blocks[0].body, "one\ntwo");
    assert!(scene.blocks[0].tail.is_empty());
}

#[test]
fn the_instructions_block_shows_every_file_and_its_receipt() {
    let row = |n: u32| format!("d{n}/AGENTS.md@4f2a91c · the project's · 10 B · sha256 ab");
    let rows: Vec<String> = (0..6).map(row).collect();
    let text = format!(
        "{}\nnot loaded: CLAUDE.md, because AGENTS.md is beside it and differs\n# coverage=complete files=6 bytes=5580",
        rows.join("\n")
    );
    let mut scene = crate::scene::Scene::default();
    scene.apply(&writfold_harness::event::View::Injected {
        agent: writfold_harness::id::AgentId::MAIN,
        source: writfold_harness::instructions::SOURCE.into(),
        text,
    });
    for width in [100, 60] {
        let room = crate::cells::Room {
            draw: crate::cells::Draw::Full,
            width,
            measure: |_| 1,
        };
        let drawn: Vec<String> = (scene.blocks.iter())
            .flat_map(|block| crate::layout::lines(block, room))
            .map(|line| line.text.trim_end().to_owned())
            .collect();
        let all = drawn.join("\n");
        assert!(
            drawn[0].starts_with("◆ Instructions(6 files) · your notes and"),
            "{all}"
        );
        for n in 0..6 {
            assert!(
                all.contains(&format!("  ⎿ d{n}/AGENTS.md@4f2a91c")),
                "{all}"
            );
        }
        assert!(all.contains("  ⎿ not loaded: CLAUDE.md, because"), "{all}");
        assert_eq!(
            drawn.last().map(String::as_str),
            Some("  ⎿ complete · 6 files · 5.5 KiB")
        );
        assert!(
            drawn.iter().all(|line| line.chars().count() <= width),
            "{all}"
        );
    }
}
