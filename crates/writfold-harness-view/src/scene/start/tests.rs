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
fn the_start_block_is_a_summary_and_one_receipt_line_of_the_worst_coverage() {
    let scene = scene();
    let block = &scene.blocks[0];
    assert_eq!(block.kind, BlockKind::Host);
    let shown = texts(&lines(block, room()));
    assert!(shown.starts_with("◆ Session(start)"), "{shown}");
    assert!(shown.contains("run: Harness session\n"), "{shown}");
    assert!(
        shown.contains("last note: started by writfold-agent\n"),
        "{shown}"
    );
    assert!(shown.contains("no policy configured"), "{shown}");
    assert!(shown.ends_with("partial · 3/3 records"), "{shown}");
    assert!(
        !shown.contains("coverage=") && !shown.contains("q=b5"),
        "{shown}"
    );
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
