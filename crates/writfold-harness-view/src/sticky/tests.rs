//! Unit tests for `writfold_harness_view::sticky` (#1908).
use super::*;
use crate::cells::Draw;
use crate::glyph::mapped_cells;

fn room(width: usize) -> Room {
    Room {
        width,
        measure: |_| 1,
        draw: Draw::Full,
    }
}

fn anchor(first_line: &str, turn: usize, line_count: usize, rewound: bool) -> Anchor {
    Anchor {
        span: Span { start: 0, end: 2 },
        turn,
        first_line: first_line.to_owned(),
        places: Vec::new(),
        named: Vec::new(),
        line_count,
        rewound,
    }
}

#[test]
fn badge_tiers_match_rfc_widths() {
    let a = anchor("Refactor the retry loop in http client", 3, 1, false);
    let r100 = render(&a, 42, false, room(100));
    assert_eq!(cells(&r100[0].text, |_| 1), 100);
    assert!(r100[0].text.starts_with("❯ Refactor"));
    assert!(r100[0].text.ends_with("TURN 3 · 42 above "));
    assert_eq!(r100[0].fill, Fill::Band);
    assert_eq!(r100[0].tone, Tone::Accent);
    assert_eq!(r100[1].fill, Fill::None);
    assert_eq!(r100[1].tone, Tone::Faint);
    assert_eq!(r100[1].text, "─".repeat(100));

    let r80 = render(&a, 42, false, room(80));
    assert_eq!(cells(&r80[0].text, |_| 1), 80);
    assert!(r80[0].text.ends_with("T3 · 42 above "));

    let r60 = render(&a, 42, false, room(60));
    assert_eq!(cells(&r60[0].text, |_| 1), 60);
    assert!(r60[0].text.ends_with("T3 · +42 "));

    let r48 = render(&a, 42, false, room(48));
    assert_eq!(cells(&r48[0].text, |_| 1), 48);
    assert!(r48[0].text.ends_with("T3 "));
}

#[test]
fn multiline_pre_cut_and_rewound_badges() {
    let multi = anchor("First line of prompt", 4, 4, false);
    assert!(
        render(&multi, 28, false, room(100))[0]
            .text
            .ends_with("TURN 4 · 4L · 28 above ")
    );

    let cut = anchor("Earlier task", 2, 1, false);
    let [c100, _] = render(&cut, 38, true, room(100));
    assert!(c100.text.ends_with("TURN 2 · PRE-CUT · 38 above "));
    assert!(c100.runs().any(|(t, s)| t == Tone::Warn && s == "PRE-CUT"));
    assert!(
        render(&cut, 38, true, room(80))[0]
            .text
            .ends_with("T2 · CUT · 38 above ")
    );
    assert!(
        render(&cut, 38, true, room(60))[0]
            .text
            .ends_with("T2 · CUT ")
    );
    assert!(render(&cut, 38, true, room(48))[0].text.ends_with("T2! "));

    let rw = anchor("Abandoned idea", 3, 1, true);
    let [rw100, _] = render(&rw, 51, false, room(100));
    assert_eq!(rw100.tone, Tone::Dim);
    assert!(rw100.text.ends_with("TURN 3 · REWOUND · 51 above "));
    assert!(rw100.runs().any(|(t, s)| t == Tone::Warn && s == "REWOUND"));
    assert!(
        render(&rw, 51, false, room(60))[0]
            .text
            .ends_with("T3 · RWD ")
    );
}

#[test]
fn preserves_at_paths_and_named_tones_and_never_overflows_width() {
    let mut a = anchor("Check @src/client.rs and \\x1b[31m in detail", 1, 1, false);
    a.places = vec![(6, 20)];
    a.named = vec![(25, 33)];
    let [row0, _] = render(&a, 12, false, room(100));
    assert!(
        row0.runs()
            .any(|(t, s)| t == Tone::Host && s == "@src/client.rs")
    );
    assert!(
        row0.runs()
            .any(|(t, s)| t == Tone::Warn && s == "\\x1b[31m")
    );

    let ascii_room = |width| Room {
        width,
        measure: |ch| mapped_cells(ch).unwrap_or(1),
        draw: Draw::Full,
    };
    for width in [0, 1, 4, 10, 20, 40, 59, 60, 79, 80, 99, 100, 140] {
        let [r0, r1] = render(&a, 999, true, ascii_room(width));
        assert!(cells(&r0.text, ascii_room(width).measure) <= width);
        assert!(cells(&r1.text, ascii_room(width).measure) <= width);
    }
}

#[test]
fn rewind_notice_marks_prompts_from_keep_onward() {
    assert_eq!(
        rewind_keep("rewound: the conversation is back before prompt 2"),
        Some(1)
    );
    assert_eq!(rewind_keep("other notice"), None);
    let mut anchors = Anchors::default();
    for t in 0..3 {
        anchors
            .prompts
            .push(anchor(&format!("p{t}"), t + 1, 1, false));
        anchors.spans.push(Span {
            start: t * 10,
            end: t * 10 + 1,
        });
    }
    anchors.mark_rewound(1);
    assert!(!anchors.prompts[0].rewound);
    assert!(anchors.prompts[1].rewound);
    assert!(anchors.prompts[2].rewound);
}
