//! Integration and property tests for the sticky prompt bar (#1908).
use super::*;
use crate::edge::{Page as PagerKey, Reader, pick::Local};
use crate::pager::Pager;
use crate::select::Unit;
use crate::theme::{Depth, Theme};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use std::sync::Arc;
use std::time::Instant;
use writfold_harness::event::{Compacted, View};
use writfold_harness::id::AgentId;
use writfold_harness_view::cells::{Draw, Room};
use writfold_harness_view::line::{Fill, Line, Tone};
use writfold_harness_view::live::Composer;
use writfold_harness_view::scene::Scene;
use writfold_harness_view::sticky::{self, Anchor, Anchors, Span};
use writfold_harness_view::transcript::transcript_with_anchors;

fn one(_: char) -> usize {
    1
}

fn room(width: usize) -> Room {
    Room {
        width,
        measure: one,
        draw: Draw::Full,
    }
}

fn make_lines(n: usize) -> Vec<Line> {
    (0..n)
        .map(|i| Line::new(Tone::Plain, format!("line {i:02}")))
        .collect()
}

fn sample_anchors() -> Arc<Anchors> {
    let spans = vec![
        Span { start: 0, end: 2 },
        Span { start: 15, end: 17 },
        Span { start: 35, end: 36 },
    ];
    let prompts = vec![
        Anchor {
            span: spans[0],
            turn: 1,
            first_line: "First user prompt".into(),
            places: Vec::new(),
            named: Vec::new(),
            line_count: 2,
            rewound: false,
        },
        Anchor {
            span: spans[1],
            turn: 2,
            first_line: "Second prompt with @src/lib.rs".into(),
            places: vec![(19, 30)],
            named: Vec::new(),
            line_count: 1,
            rewound: false,
        },
        Anchor {
            span: spans[2],
            turn: 3,
            first_line: "Third prompt".into(),
            places: Vec::new(),
            named: Vec::new(),
            line_count: 1,
            rewound: false,
        },
    ];
    Arc::new(Anchors {
        prompts,
        spans,
        latest_cut: None,
    })
}

#[test]
fn fixed_coordinate_projection_and_clearance_in_full_screen() {
    let mut full = Full::default();
    let chrome = vec![Line::new(Tone::Dim, "chrome"); 4];
    full.set(make_lines(50), Vec::new(), chrome, 16);
    full.set_anchors(sample_anchors(), room(100));
    // Viewport page = 16 - 4 = 12 rows. Scroll to top = 5 (prompt 0 ended at 2).
    full.moved(Move::Top);
    full.moved(Move::Down(5));
    let view = full.view(one);
    assert_eq!(view.len(), 16);
    let r0 = view[0].line.as_ref().map(|l| l.text.as_str()).unwrap_or("");
    let r1 = view[1].line.as_ref().map(|l| l.text.as_str()).unwrap_or("");
    assert!(r0.starts_with("❯ First user prompt"), "{r0:?}");
    assert!(r0.ends_with("TURN 1 · 2L · 5 above "), "{r0:?}");
    assert_eq!(view[0].line.as_ref().map(|l| l.fill), Some(Fill::Band));
    assert_eq!(r1, "─".repeat(100));
    // Fixed-coordinate projection: transcript row r renders at screen row r - top.
    assert_eq!(
        view[2].line.as_ref().map(|l| l.text.as_str()),
        Some("line 07")
    );
    assert_eq!(
        view[10].line.as_ref().map(|l| l.text.as_str()),
        Some("line 15")
    );

    // Move to top = 14: next prompt starts at 15 in [14, 16) -> sticky yields!
    full.moved(Move::Down(9));
    let view = full.view(one);
    assert_eq!(
        view[0].line.as_ref().map(|l| l.text.as_str()),
        Some("line 14")
    );
    assert_eq!(
        view[1].line.as_ref().map(|l| l.text.as_str()),
        Some("line 15")
    );

    // Short viewport (< 8 rows): sticky never appears.
    full.set(
        Vec::new(),
        Vec::new(),
        vec![Line::new(Tone::Dim, "c"); 4],
        11,
    );
    full.moved(Move::Top);
    full.moved(Move::Down(5));
    let short = full.view(one);
    assert_eq!(
        short[0].line.as_ref().map(|l| l.text.as_str()),
        Some("line 05")
    );
}

#[test]
fn click_to_jump_selection_exclusion_and_drag_autoscroll() {
    let mut full = Full::default();
    full.set(
        make_lines(50),
        Vec::new(),
        vec![Line::new(Tone::Dim, "c"); 2],
        14,
    );
    full.set_anchors(sample_anchors(), room(100));
    full.moved(Move::Top);
    full.moved(Move::Down(20));
    // Prompt 1 (span 15..17) is pinned at rows 0..2.
    assert_eq!(full.sticky_rows(), 2);
    // Rows 0 and 1 are non-selectable chrome.
    assert!(!full.press((0, 3), Unit::Cell));
    assert!(!full.press((1, 3), Unit::Cell));
    // Row 1 click is a no-op.
    assert!(!full.click_sticky(1));
    assert_eq!(full.sticky_rows(), 2);
    // Selecting on row 2 selects transcript row top + 2 = 22.
    assert!(full.press((2, 0), Unit::Line));
    assert_eq!(full.text(one).as_deref(), Some("line 22"));
    // Dragging up into row <= sticky_rows auto-scrolls up by 1.
    full.drag((2, 0));
    assert_eq!(full.text(one).as_deref(), Some("line 21\nline 22"));
    assert!(full.unpick());

    // Clicking row 0 jumps to prompt 1's start (row 15) and lands unpinned.
    assert!(full.click_sticky(0));
    assert_eq!(full.sticky_rows(), 0);
    let view = full.view(one);
    assert_eq!(
        view[0].line.as_ref().map(|l| l.text.as_str()),
        Some("line 15")
    );
}

#[test]
fn prompt_jump_moves_and_edge_keys_work_for_full_and_pager() {
    let mut full = Full::default();
    full.set(
        make_lines(50),
        Vec::new(),
        vec![Line::new(Tone::Dim, "c"); 2],
        14,
    );
    full.set_anchors(sample_anchors(), room(100));
    // Starts following end at top = 50 - 12 = 38.
    full.moved(Move::PrevPrompt);
    assert_eq!(full.sticky_rows(), 0);
    assert_eq!(
        full.view(one)[0].line.as_ref().map(|l| l.text.as_str()),
        Some("line 35")
    );
    full.moved(Move::PrevPrompt);
    assert_eq!(
        full.view(one)[0].line.as_ref().map(|l| l.text.as_str()),
        Some("line 15")
    );
    full.moved(Move::NextPrompt);
    assert_eq!(
        full.view(one)[0].line.as_ref().map(|l| l.text.as_str()),
        Some("line 35")
    );

    // Reader decodes Alt+Up/Down in full screen and [ ] / Alt+Up/Down in pager.
    let mut reader = Reader::default();
    let mut local = Local {
        full: true,
        ..Local::default()
    };
    let mut owner = crate::edge::owner::ScreenOwner::default();
    let now = Instant::now();
    let alt_up = Event::Key(KeyEvent::new(KeyCode::Up, KeyModifiers::ALT));
    let alt_dn = Event::Key(KeyEvent::new(KeyCode::Down, KeyModifiers::ALT));
    let got_up = reader.take(alt_up.clone(), (0, 0, now), &mut local, &mut owner);
    let got_dn = reader.take(alt_dn.clone(), (0, 0, now), &mut local, &mut owner);
    assert_eq!(got_up, vec![crate::edge::Input::Scroll(Move::PrevPrompt)]);
    assert_eq!(got_dn, vec![crate::edge::Input::Scroll(Move::NextPrompt)]);

    reader.open_pager();
    local.full = false;
    let br_l = Event::Key(KeyEvent::new(KeyCode::Char('['), KeyModifiers::NONE));
    let br_r = Event::Key(KeyEvent::new(KeyCode::Char(']'), KeyModifiers::NONE));
    assert_eq!(
        reader.take(br_l, (0, 0, now), &mut local, &mut owner),
        vec![crate::edge::Input::Page(PagerKey::PrevPrompt)]
    );
    assert_eq!(
        reader.take(br_r, (0, 0, now), &mut local, &mut owner),
        vec![crate::edge::Input::Page(PagerKey::NextPrompt)]
    );
    assert_eq!(
        reader.take(alt_up, (0, 0, now), &mut local, &mut owner),
        vec![crate::edge::Input::Page(PagerKey::PrevPrompt)]
    );
    assert_eq!(
        reader.take(alt_dn, (0, 0, now), &mut local, &mut owner),
        vec![crate::edge::Input::Page(PagerKey::NextPrompt)]
    );
}

#[test]
fn scroll_region_shift_never_touches_sticky_rows() {
    let mut page = Page::new(14, one);
    page.set_width(100);
    page.set_anchors(sample_anchors(), room(100));
    let theme = Theme::new(Depth::True, false);
    let commit: Vec<Line> = (0..50)
        .map(|i| {
            Line::new(
                Tone::Plain,
                format!("long body transcript row number {i:02} with content"),
            )
        })
        .collect();
    let frame = Frame {
        commit,
        live: vec![Line::new(Tone::Dim, "chrome"); 2],
        fixed: 2,
        cursor: None,
    };
    let _ = page.paint(frame, &theme, true);
    page.scroll(Move::Top);
    page.scroll(Move::Down(20));
    let _ = page.paint(
        Frame {
            commit: Vec::new(),
            live: vec![Line::new(Tone::Dim, "chrome"); 2],
            fixed: 2,
            cursor: None,
        },
        &theme,
        true,
    );
    // Scroll down by 1 while sticky stays active (rows 0..2): terminal shift
    // must start at 1-indexed row 3 (`\x1b[3;1H`), never at row 1.
    page.scroll(Move::Down(1));
    let out = page.paint(
        Frame {
            commit: Vec::new(),
            live: vec![Line::new(Tone::Dim, "chrome"); 2],
            fixed: 2,
            cursor: None,
        },
        &theme,
        true,
    );
    assert!(
        out.contains("\x1b[3;1H\x1b[1M"),
        "expected shift at row 3: {out:?}"
    );
    assert!(
        !out.contains("\x1b[1;1H\x1b[1M"),
        "must never shift row 1: {out:?}"
    );
}

fn compacted_and_rewound_scene() -> Scene {
    let mut scene = Scene::default();
    let lines = |tag: &str, count: usize| {
        (0..count)
            .map(|i| format!("{tag} line {i}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    scene.apply(&View::Prompt {
        agent: AgentId::MAIN,
        text: "First task".into(),
        places: Vec::new(),
        blocks: Vec::new(),
    });
    scene.apply(&View::Text {
        agent: AgentId::MAIN,
        text: lines("reply1", 15),
    });
    scene.apply(&View::Compacted {
        agent: AgentId::MAIN,
        cut: Compacted {
            asked: true,
            inside: false,
            dropped: 5,
            kept: 2,
            prompts: 1,
            was: Some(12_000),
            estimated: 0,
            summary: Ok(200),
            rows: Vec::new(),
        },
    });
    scene.apply(&View::Prompt {
        agent: AgentId::MAIN,
        text: "Second task to rewind".into(),
        places: Vec::new(),
        blocks: Vec::new(),
    });
    scene.apply(&View::Text {
        agent: AgentId::MAIN,
        text: lines("reply2", 15),
    });
    scene.apply(&View::Rewound {
        agent: AgentId::MAIN,
        keep: 1,
    });
    scene.apply(&View::Prompt {
        agent: AgentId::MAIN,
        text: "Third active task".into(),
        places: Vec::new(),
        blocks: Vec::new(),
    });
    scene.apply(&View::Text {
        agent: AgentId::MAIN,
        text: lines("reply3", 20),
    });
    scene
}

#[test]
fn compaction_rewind_and_pager_sticky_end_to_end() {
    let scene = compacted_and_rewound_scene();
    // 1. Composer (full screen) records all 3 prompts, compaction cut, and rewind.
    let mut composer = Composer::default();
    let _ = composer.prepare_open(&scene, room(100));
    let anchors = composer.anchors();
    assert_eq!(anchors.prompts.len(), 3);
    assert!(sticky::is_pre_cut(anchors.spans[0], anchors.latest_cut));
    assert!(!sticky::is_pre_cut(anchors.spans[1], anchors.latest_cut));
    assert!(!anchors.prompts[0].rewound);
    assert!(anchors.prompts[1].rewound);
    assert!(!anchors.prompts[2].rewound);

    // 2. Pager renders sticky header with PRE-CUT, REWOUND, and click-to-jump.
    let (rows, p_anchors) = transcript_with_anchors(&scene, room(100), None);
    assert_eq!(p_anchors.prompts.len(), 3);
    assert!(p_anchors.prompts[1].rewound);
    let theme = Theme::new(Depth::None, false);
    let mut pager = Pager::default();
    pager.set_anchors(p_anchors.clone());
    pager.moved(PagerKey::Top, rows.len(), 12);
    for _ in 0..4 {
        pager.moved(PagerKey::Down, rows.len(), 12);
    }
    let out1 = pager.screen(("output", rows.clone(), None), (room(100), 13), &theme);
    assert!(out1.contains("TURN 1 · PRE-CUT · 4 above"), "{out1:?}");
    assert!(pager.click_sticky(0));
    assert_eq!(pager.window(rows.len(), 12).0, p_anchors.spans[0].start);

    pager.moved(PagerKey::NextPrompt, rows.len(), 12);
    for _ in 0..4 {
        pager.moved(PagerKey::Down, rows.len(), 12);
    }
    let out2 = pager.screen(("output", rows.clone(), None), (room(100), 13), &theme);
    assert!(out2.contains("TURN 2 · REWOUND · 4 above"), "{out2:?}");

    // 3. Opened child pane gets empty anchors and shows no sticky header.
    let (child_rows, child_anchors) =
        transcript_with_anchors(&scene, room(100), Some(AgentId::MAIN));
    assert!(child_anchors.prompts.is_empty());
    let crumb = Line::new(Tone::Strong, "child · running");
    let open_out = pager.open_screen((&crumb, child_rows, &[]), (room(100), 13), &theme);
    assert!(!open_out.contains("TURN 1"), "{open_out:?}");
}
