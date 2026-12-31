use super::*;
use writfold_harness_view::line::Tone;

const ROOM: Room = Room {
    draw: writfold_harness_view::cells::Draw::Full,
    width: 100,
    measure: |_| 1,
};

fn rows(n: usize) -> Vec<Line> {
    (0..n)
        .map(|i| Line::new(Tone::Plain, format!("row {i}")))
        .collect()
}

#[test]
fn it_opens_at_the_end_and_scrolls_within_the_transcript() {
    let all = rows(50);
    let mut pager = Pager::default();
    let theme = Theme::new(crate::theme::Depth::True, false);
    assert!(
        pager
            .screen(("output", all.clone(), None), (ROOM, 11), &theme)
            .contains("rows 41–50 of 50")
    );
    pager.moved(Page::Top, 50, 10);
    assert!(
        pager
            .screen(("output", all.clone(), None), (ROOM, 11), &theme)
            .contains("rows 1–10 of 50")
    );
    pager.moved(Page::Up, 50, 10);
    assert!(
        pager
            .screen(("output", all.clone(), None), (ROOM, 11), &theme)
            .contains("rows 1–10")
    );
    pager.moved(Page::Forward, 50, 10);
    assert!(
        pager
            .screen(("output", all.clone(), None), (ROOM, 11), &theme)
            .contains("rows 10–19")
    );
    pager.moved(Page::Bottom, 50, 10);
    pager.moved(Page::Down, 50, 10);
    assert!(
        pager
            .screen(("output", all, None), (ROOM, 11), &theme)
            .contains("rows 41–50")
    );
}

#[test]
fn a_short_transcript_fits_and_pads() {
    let screen = Pager::default().screen(
        ("output", rows(2), None),
        (ROOM, 6),
        &Theme::new(crate::theme::Depth::True, false),
    );
    assert!(screen.contains("row 0") && screen.contains("rows 1–2 of 2"));
}

#[test]
fn a_selection_in_the_pager_is_drawn_and_said_where_the_row_count_was() {
    let theme = Theme::new(crate::theme::Depth::None, false);
    for width in [100, 60] {
        let room = Room { width, ..ROOM };
        let mut pager = Pager::default();
        pager.screen(("output", rows(9), None), (room, 4), &theme);
        assert!(pager.press((0, 4), Unit::Cell));
        pager.drag((1, 4));
        assert_eq!(pager.picked(|_| 1).as_deref(), Some("6\nrow 7"));
        let copying = Copying::Copied(status::Picked::of("6\nrow 7"), "xsel");
        let out = pager.screen(("output", rows(12), Some(&copying)), (room, 4), &theme);
        assert!(
            out.contains("row 6\x1b[0m\x1b[5G\x1b[7m6\x1b[0m"),
            "{out:?}"
        );
        assert!(
            out.contains("row 7\x1b[0m\x1b[1G\x1b[7mrow 7\x1b[0m"),
            "{out:?}"
        );
        assert!(out.contains("✓ copied 2 lines"), "{out:?}");
        assert!(out.contains("ESC back"), "{out:?}");
        assert!(!out.contains("of 12"), "{out:?}");
        assert!(pager.unpick());
        let out = pager.screen(("output", rows(12), None), (room, 4), &theme);
        assert!(out.contains("rows 10–12 of 12"), "{out:?}");
    }
}

/// #1798: Pager scroll place and active selection survive width resizes
/// (`120 -> 60 -> 120`) and copy byte-identical text before and after.
#[test]
fn pager_scroll_and_selection_survive_width_resize() -> Result<(), String> {
    use writfold_harness::event::View;
    use writfold_harness::id::AgentId;
    use writfold_harness_view::{scene::Scene, transcript};

    let mut scene = Scene::default();
    scene.apply(&View::AgentAdded {
        agent: AgentId::MAIN,
        parent: None,
        name: "main".into(),
    });
    for i in 0..15 {
        scene.apply(&View::Prompt {
            agent: AgentId::MAIN,
            text: format!("pager prompt {i} with enough words to rewrap cleanly at sixty columns"),
            places: Vec::new(),
            blocks: Vec::new(),
        });
        scene.apply(&View::Text {
            agent: AgentId::MAIN,
            text: format!(
                "pager reply {i}: one two three four five six seven eight nine ten eleven"
            ),
        });
    }
    let theme = Theme::new(crate::theme::Depth::None, false);
    let mut pager = Pager::default();
    let draw_at = |pager: &mut Pager, width: usize| {
        let room = Room { width, ..ROOM };
        let (rows, _, metas) = transcript::transcript_with_meta(&scene, room, None);
        let total = rows.len();
        let out = pager.screen_with_meta(("output", rows, metas, None), (room, 10), &theme);
        (out, total)
    };
    let (_, total120) = draw_at(&mut pager, 120);
    pager.moved(Page::Top, total120, 9);
    pager.moved(Page::Down, total120, 9);
    pager.moved(Page::Down, total120, 9);
    draw_at(&mut pager, 120);
    let top_before = pager.top.ok_or("scrolled")?;
    let top_block_before = pager.pane.metas()[top_before].block;
    assert!(pager.press((1, 4), Unit::Cell));
    pager.drag((3, 25));
    let copy_before = pager.picked(|_| 1).ok_or("pager selection")?;
    assert!(!copy_before.is_empty());

    for width in [60, 120, 48, 100] {
        draw_at(&mut pager, width);
        let top_idx = pager
            .top
            .ok_or_else(|| format!("stays scrolled at {width}"))?;
        assert_eq!(
            pager.pane.metas()[top_idx].block,
            top_block_before,
            "anchor block drifted at {width}"
        );
        assert_eq!(
            pager.picked(|_| 1).as_deref(),
            Some(copy_before.as_str()),
            "pager selection changed at {width}"
        );
    }
    Ok(())
}

fn search_scene() -> Scene {
    use writfold_harness::event::View;
    use writfold_harness::id::AgentId;

    let mut scene = Scene::default();
    scene.apply(&View::AgentAdded {
        agent: AgentId::MAIN,
        parent: None,
        name: "main".into(),
    });
    scene.apply(&View::Text {
        agent: AgentId::MAIN,
        text: "first Needle appears near the start of a long sentence so it wraps when narrow"
            .into(),
    });
    scene.apply(&View::Text {
        agent: AgentId::MAIN,
        text: "second needle in lowercase and third NEEDLE in uppercase".into(),
    });
    scene
}

fn draw_pager_scene(
    pager: &mut Pager,
    scene: &Scene,
    width: usize,
) -> (String, Vec<Line>, Vec<RowMeta>) {
    let theme = Theme::new(crate::theme::Depth::None, false);
    let room = Room { width, ..ROOM };
    let (rows, _, metas) =
        writfold_harness_view::transcript::transcript_with_meta(scene, room, None);
    let out = pager.screen_with_meta(
        ("output", rows.clone(), metas.clone(), None),
        (room, 8),
        &theme,
    );
    (out, rows, metas)
}

/// #1802: `/` search smart-case, `Enter` keep, `n`/`N` cycling with wrap, and no bell.
#[test]
fn pager_search_smart_case_and_cycling() {
    let scene = search_scene();
    let mut pager = Pager::default();
    let (_, rows80, metas80) = draw_pager_scene(&mut pager, &scene, 80);

    pager.handle_search(Page::SearchStart, Some(&scene), None, &rows80, &metas80, 7);
    for ch in "needle".chars() {
        pager.handle_search(
            Page::SearchChar(ch),
            Some(&scene),
            None,
            &rows80,
            &metas80,
            7,
        );
    }
    assert_eq!(pager.search.matches.len(), 3);
    assert_eq!(pager.search.current, Some(0));
    let (out, _, _) = draw_pager_scene(&mut pager, &scene, 80);
    assert!(out.contains("1 of 3"), "{out:?}");
    assert!(!out.contains('\x07'), "no terminal bell");

    pager.handle_search(Page::SearchEnter, Some(&scene), None, &rows80, &metas80, 7);
    assert!(pager.search.active && !pager.search.typing);
    for (key, want) in [
        (Page::NextMatch, Some(1)),
        (Page::NextMatch, Some(2)),
        (Page::NextMatch, Some(0)),
        (Page::PrevMatch, Some(2)),
    ] {
        pager.handle_search(key, Some(&scene), None, &rows80, &metas80, 7);
        assert_eq!(pager.search.current, want);
    }
}

/// #1802: Uppercase smart-case, cross-wrap width resize, `Esc` cancel keeping
/// place, and dim `not found` with no bell.
#[test]
fn pager_search_resize_cancel_and_not_found() {
    let scene = search_scene();
    let mut pager = Pager::default();
    let (_, rows40, metas40) = draw_pager_scene(&mut pager, &scene, 40);

    pager.handle_search(Page::SearchStart, Some(&scene), None, &rows40, &metas40, 7);
    for ch in "NEEDLE".chars() {
        pager.handle_search(
            Page::SearchChar(ch),
            Some(&scene),
            None,
            &rows40,
            &metas40,
            7,
        );
    }
    assert_eq!(pager.search.matches.len(), 1);
    let (out, _, _) = draw_pager_scene(&mut pager, &scene, 40);
    assert!(out.contains("1 of 1") && out.contains("\x1b[7m"), "{out:?}");

    let (out120, rows120, metas120) = draw_pager_scene(&mut pager, &scene, 120);
    assert!(
        out120.contains("1 of 1") && out120.contains("\x1b[7m"),
        "{out120:?}"
    );

    let top_before_esc = pager.top;
    assert!(pager.handle_search(
        Page::SearchCancel,
        Some(&scene),
        None,
        &rows120,
        &metas120,
        7,
    ));
    assert_eq!(pager.top, top_before_esc);

    let (_, rows80, metas80) = draw_pager_scene(&mut pager, &scene, 80);
    pager.start_find(
        "no-such-phrase-anywhere".into(),
        Some(&scene),
        None,
        &rows80,
        &metas80,
        7,
    );
    let (miss, _, _) = draw_pager_scene(&mut pager, &scene, 80);
    assert!(
        miss.contains("not found") && !miss.contains('\x07'),
        "{miss:?}"
    );
}
