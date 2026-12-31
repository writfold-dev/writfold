//! In-process deterministic zero-PTY ANSI terminal simulator (`VtLineSim`)
//! verifying live-region damage writes, 2-row sticky prompt transitions (#1908),
//! cursor restoration, `DECSC`/`DECRC`, `DECSCUSR`, `DECSET 2026/1049`, and
//! `NO_COLOR` zero-SGR guarantees (#1923, Collet RFC-0006 pattern).

#![forbid(unsafe_code)]

#[path = "vt_sim/engine.rs"]
mod engine;

use engine::VtLineSim;
use std::fmt::Write as _;
use unicode_width::UnicodeWidthChar;
use writfold_harness_view::{
    cells::{Draw, Room},
    damage::{self, Patch},
    line::{Line, Tone},
    sticky::{Anchor, Anchors, STICKY_HEIGHT, Span},
};

const BEGIN_SYNC: &str = "\x1b[?2026h";
const END_SYNC: &str = "\x1b[?2026l";
const ALT_ENTER: &str = "\x1b[?1049h";
const ALT_LEAVE: &str = "\x1b[?1049l";
const HIDE_CURSOR: &str = "\x1b[?25l";
const SHOW_CURSOR: &str = "\x1b[?25h";

struct LiveRegionWriter {
    painted: Vec<Line>,
    cursor: (usize, usize),
    color: bool,
}

impl LiveRegionWriter {
    fn new(color: bool) -> Self {
        Self {
            painted: Vec::new(),
            cursor: (0, 0),
            color,
        }
    }

    fn move_row(out: &mut String, from: usize, to: usize) {
        if to > from {
            let _ = write!(out, "\x1b[{}B", to - from);
        } else if to < from {
            let _ = write!(out, "\x1b[{}A", from - to);
        }
    }

    fn write_frame(&mut self, next: &[Line], next_cursor: Option<(usize, usize)>) -> Vec<u8> {
        let mut out = format!("{BEGIN_SYNC}{HIDE_CURSOR}");
        Self::move_row(&mut out, self.cursor.0, 0);
        out.push('\r');

        let mut row_at = 0_usize;
        for patch in damage::diff(&self.painted, next) {
            match patch {
                Patch::Set { row, line } => {
                    Self::move_row(&mut out, row_at, row);
                    out.push_str("\r\x1b[2K");
                    if self.color {
                        let sgr = match line.tone {
                            Tone::Accent => "\x1b[38;2;240;93;59m",
                            Tone::Good => "\x1b[38;2;78;192;122m",
                            Tone::Dim => "\x1b[38;2;133;139;152m",
                            _ => "\x1b[39m",
                        };
                        out.push_str(sgr);
                        out.push_str(&line.text);
                        out.push_str("\x1b[0m");
                    } else {
                        out.push_str(&line.text);
                    }
                    row_at = row;
                }
                Patch::Truncate { rows: from } => {
                    Self::move_row(&mut out, row_at, from);
                    out.push_str("\r\x1b[0J");
                    row_at = from;
                }
            }
        }
        let target = next_cursor.unwrap_or((0, 0));
        Self::move_row(&mut out, row_at, target.0);
        let _ = write!(out, "\x1b[{}G", target.1 + 1);
        if next_cursor.is_some() {
            out.push_str(SHOW_CURSOR);
        }
        out.push_str(END_SYNC);
        self.painted = next.to_vec();
        self.cursor = target;
        out.into_bytes()
    }
}

fn assert_matches_vt100(sim: &VtLineSim, vt: &vt100::Parser, label: &str) {
    let screen = vt.screen();
    for r in 0..sim.rows {
        let mut vt_row = String::new();
        for c in 0..sim.cols {
            if let Some(cell) =
                screen.cell(u16::try_from(r).unwrap_or(0), u16::try_from(c).unwrap_or(0))
                && !cell.is_wide_continuation()
            {
                let contents = cell.contents();
                vt_row.push_str(if contents.is_empty() { " " } else { &contents });
            }
        }
        assert_eq!(sim.row_text(r), vt_row.trim_end(), "{label}: row {r}");
    }
    let (vr, vc) = screen.cursor_position();
    assert_eq!(
        sim.cursor(),
        (usize::from(vr), usize::from(vc)),
        "{label}: cursor"
    );
}

#[test]
fn vt_sim_verifies_live_region_grow_shrink_tail_clear_and_cursor_restore() {
    let (cols, rows) = (80, 14);
    let (mut sim, mut vt) = (VtLineSim::new(cols, rows), vt100::Parser::new(14, 80, 0));
    let mut writer = LiveRegionWriter::new(true);
    let frames = [
        (
            vec![
                Line::new(Tone::Dim, "────────────────────────────────────────"),
                Line::new(Tone::Accent, "❯ /help"),
                Line::new(Tone::Dim, "────────────────────────────────────────"),
                Line::new(Tone::Plain, "  ~/src/harbor   AUTO   WK 38%"),
                Line::new(Tone::Plain, "  ESC×2 rewind   S-TAB mode   ^O pager"),
            ],
            Some((1, 7)),
        ),
        (
            vec![
                Line::new(Tone::Dim, "────────────────────────────────────────"),
                Line::new(Tone::Accent, "❯ /hel"),
                Line::new(Tone::Dim, "────────────────────────────────────────"),
                Line::new(Tone::Dim, "  commands · enter runs · esc closes"),
                Line::new(Tone::Accent, "▸ /help  the commands and the keys"),
                Line::new(Tone::Plain, "  ~/src/harbor   AUTO   WK 38%"),
                Line::new(Tone::Plain, "  ESC×2 rewind   S-TAB mode   ^O pager"),
            ],
            Some((1, 6)),
        ),
        (
            vec![
                Line::new(Tone::Dim, "──────────"),
                Line::new(Tone::Accent, "❯ ok"),
                Line::new(Tone::Dim, "──────────"),
                Line::new(Tone::Good, "  AUTO"),
            ],
            Some((1, 4)),
        ),
    ];

    for (step, (lines, cursor)) in frames.iter().enumerate() {
        let bytes = writer.write_frame(lines, *cursor);
        sim.feed(&bytes);
        vt.process(&bytes);
        sim.assert_sync_balanced();
        assert_matches_vt100(&sim, &vt, &format!("grow-shrink step {step}"));
        for (r, expected) in lines.iter().enumerate() {
            assert_eq!(sim.row_text(r), expected.text, "step {step} row {r}");
        }
        for r in lines.len()..rows {
            assert_eq!(sim.row_text(r), "", "step {step} stale tail on row {r}");
        }
        assert_eq!(sim.cursor(), cursor.unwrap_or((0, 0)));
    }
    assert_eq!(
        (sim.sync_begins, sim.sync_ends),
        (frames.len(), frames.len())
    );
}

fn sticky_fixture() -> (Anchors, Vec<Line>) {
    let spans = vec![
        Span { start: 0, end: 1 },
        Span { start: 10, end: 11 },
        Span { start: 22, end: 23 },
    ];
    let mk = |span: Span, turn: usize, text: &str| Anchor {
        span,
        turn,
        first_line: text.into(),
        places: Vec::new(),
        named: Vec::new(),
        line_count: 1,
        rewound: false,
    };
    let anchors = Anchors {
        prompts: vec![
            mk(spans[0], 1, "fix timeout default in config.rs"),
            mk(spans[1], 2, "verify /status and @src/net/retry.rs"),
            mk(spans[2], 3, "run cargo test"),
        ],
        spans,
        latest_cut: None,
    };
    let transcript = (0..30_usize)
        .map(|r| match r {
            0 => Line::new(Tone::Plain, "❯ fix timeout default in config.rs"),
            10 => Line::new(Tone::Plain, "❯ verify /status and @src/net/retry.rs"),
            22 => Line::new(Tone::Plain, "❯ run cargo test"),
            _ => Line::new(Tone::Plain, format!("  body line {r:02}")),
        })
        .collect();
    (anchors, transcript)
}

#[test]
fn vt_sim_verifies_two_row_sticky_prompt_transitions_and_alt_screen_roundtrip() {
    let (cols, rows) = (80, 12);
    let (mut sim, mut vt) = (VtLineSim::new(cols, rows), vt100::Parser::new(12, 80, 0));
    let (anchors, transcript) = sticky_fixture();
    let room = Room {
        width: cols,
        measure: |c| c.width().unwrap_or(0),
        draw: Draw::Full,
    };

    for top in 0..=18_usize {
        let layout = anchors.resolve(top, rows);
        let mut frame = format!("{BEGIN_SYNC}{HIDE_CURSOR}\x1b[2J");
        let mut expected_rows = Vec::with_capacity(rows);
        if let Some(pair) = anchors.header(layout, room) {
            assert_eq!(layout.sticky_rows, STICKY_HEIGHT);
            for (sr, line) in pair.iter().enumerate() {
                let _ = write!(frame, "\x1b[{};1H\x1b[2K{}", sr + 1, line.text);
                expected_rows.push(line.text.trim_end().to_owned());
            }
        }
        for sr in layout.sticky_rows..rows {
            let text = transcript.get(top + sr).map_or("", |l| l.text.as_str());
            let _ = write!(frame, "\x1b[{};1H\x1b[2K{text}", sr + 1);
            expected_rows.push(text.trim_end().to_owned());
        }
        let _ = write!(frame, "\x1b[6 q\x1b[{rows};3H{SHOW_CURSOR}{END_SYNC}");
        let bytes = frame.into_bytes();
        sim.feed(&bytes);
        vt.process(&bytes);
        sim.assert_sync_balanced();
        assert_matches_vt100(&sim, &vt, &format!("sticky top={top}"));
        assert_eq!(sim.screen_rows(), expected_rows, "top={top}");
        assert_eq!(sim.cursor_style, 6);
        if matches!(top, 0 | 9 | 10) {
            assert!(layout.pinned.is_none(), "expected clearance at top={top}");
        }
        if top == 5 {
            assert_eq!(layout.pinned, Some(0));
            assert!(sim.row_text(0).starts_with("❯ fix timeout default"));
            assert!(sim.row_text(1).starts_with("────"));
            assert_eq!(sim.row_text(2), "  body line 07");
            assert_eq!(
                (anchors.prev_prompt(top), anchors.next_prompt(top)),
                (Some(0), Some(10))
            );
        }
    }

    let (before_alt, before_cursor) = (sim.screen_rows(), sim.cursor());
    sim.feed(format!("{BEGIN_SYNC}\x1b7{ALT_ENTER}\x1b[1;1HPAGER VIEW{END_SYNC}").as_bytes());
    assert!(sim.alt_active && sim.row_text(0) == "PAGER VIEW");
    sim.feed(format!("{BEGIN_SYNC}{ALT_LEAVE}\x1b8{END_SYNC}").as_bytes());
    sim.assert_sync_balanced();
    assert!(!sim.alt_active && sim.screen_rows() == before_alt && sim.cursor() == before_cursor);
}

#[test]
fn vt_sim_randomized_edit_scroll_trace_has_zero_stale_cells_and_zero_no_color_sgr() {
    struct Rng(u64);
    impl Rng {
        fn next(&mut self, bound: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(self.0 >> 33).unwrap_or(0) % bound.max(1)
        }
    }
    let (cols, rows) = (72, 16);
    let (mut sim, mut vt) = (VtLineSim::new(cols, rows), vt100::Parser::new(16, 72, 0));
    let (mut writer, mut rng) = (LiveRegionWriter::new(false), Rng(0x1923_ABCD_EF01_2345));

    for step in 0..300_usize {
        let height = 1 + rng.next(rows - 1);
        let frame_lines: Vec<Line> = (0..height)
            .map(|r| {
                let len = rng.next(cols - 4);
                let ch = char::from(b'a' + u8::try_from((step + r) % 26).unwrap_or(0));
                let lead = if r == 0 { "❯ " } else { "  " };
                Line::new(Tone::Plain, format!("{lead}{}", ch.to_string().repeat(len)))
            })
            .collect();
        let cursor = (rng.next(height), rng.next(cols - 1));
        let bytes = writer.write_frame(&frame_lines, Some(cursor));
        sim.feed(&bytes);
        vt.process(&bytes);
        sim.assert_sync_balanced();
        assert_eq!(
            sim.color_sgr_count, 0,
            "NO_COLOR emitted SGR at step {step}"
        );
        assert_matches_vt100(&sim, &vt, &format!("random step {step}"));
        for (r, expected) in frame_lines.iter().enumerate() {
            assert_eq!(sim.row_text(r), expected.text.trim_end());
        }
        for r in frame_lines.len()..rows {
            assert_eq!(sim.row_text(r), "");
        }
        assert_eq!(sim.cursor(), cursor);
    }
}
