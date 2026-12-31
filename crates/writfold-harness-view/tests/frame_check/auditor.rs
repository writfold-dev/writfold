//! Unified multi-palette `FrameAuditor` (#1923, Collet RFC-0006 pattern).
//!
//! Sweeps Obsidian Graphite dark, Cotton Paper light, and `NO_COLOR` (`Depth::None`)
//! across responsive widths (`40, 60, 80, 96, 100, 117, 160`) and enforces:
//! - `INV-GRID`: exact cell geometry, width bounds, zero uncovered controls/tabs/bidi.
//! - `INV-CONTRAST`: real painted `(fg_rgb, bg_rgb)` WCAG 2.1 ratio (`>= 4.5:1` primary,
//!   `>= 3.0:1` muted) across BOTH Obsidian Graphite dark and Cotton Paper light.
//! - `INV-ALIGN`: shared right edge and `>= 2`-cell column gutters on declared tables & status shares.
//! - `INV-KEYCAP`: whole status/shortcut chords, `ESC` never split or dropped mid-chord.
//! - `INV-ACCENT`: closed-palette tone/fill discipline (zero unmapped `!#rrggbb`, no tone leaks).
//! - `INV-NO-COLOR`: zero ANSI colour SGR under `NO_COLOR` and text-only state distinguishability.

use super::plate::{Palette, Rgb, encode_rgb_or_unmapped, line_runs, resolve_rgb};
use writfold_harness::event::Mode;
use writfold_harness_view::cells::{Declared, Draw, Measure, Room, cells as text_cells, check};
use writfold_harness_view::line::{Line, Tone};
use writfold_harness_view::status::{self, Fields, Held, Share};

#[derive(Clone, Debug)]
pub struct AuditViolation {
    pub invariant: &'static str,
    pub screen: String,
    pub palette: &'static str,
    pub width: usize,
    pub detail: String,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AuditOptions {
    pub check_status_right_edge: bool,
    pub keycap_row: Option<usize>,
    pub min_gutter_rows: bool,
}

fn luminance((r, g, b): Rgb) -> f64 {
    let channel = |c: u8| {
        let v = f64::from(c) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

pub fn contrast_ratio(a: Rgb, b: Rgb) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

fn contrast_threshold(tone: Tone) -> Option<f64> {
    match tone {
        Tone::Faint | Tone::Heat1 | Tone::Heat2 | Tone::Heat3 => None,
        Tone::Dim | Tone::Subhead | Tone::SynComment => Some(3.0),
        _ => Some(4.5),
    }
}

fn is_decorative_only(text: &str) -> bool {
    text.chars().all(|c| {
        c.is_whitespace()
            || matches!(
                c,
                '─' | '│'
                    | '┌'
                    | '┐'
                    | '└'
                    | '┘'
                    | '├'
                    | '┤'
                    | '┬'
                    | '┴'
                    | '┼'
                    | '┆'
                    | '▎'
                    | '▫'
                    | '▪'
            )
    })
}

fn push_violation(
    out: &mut Vec<AuditViolation>,
    invariant: &'static str,
    screen: &str,
    palette: &'static str,
    width: usize,
    detail: String,
) {
    out.push(AuditViolation {
        invariant,
        screen: screen.to_owned(),
        palette,
        width,
        detail,
    });
}

fn audit_palette_runs(
    screen: &str,
    width: usize,
    rows: &[Line],
    palette: Palette,
    out: &mut Vec<AuditViolation>,
) {
    for (row_idx, line) in rows.iter().enumerate() {
        for (tone, text) in line_runs(line) {
            let (fg, bg) = resolve_rgb(tone, line.fill, palette);
            let fg_tok = encode_rgb_or_unmapped(fg, palette);
            let bg_tok = encode_rgb_or_unmapped(bg, palette);
            if fg_tok.starts_with('!') || bg_tok.starts_with('!') {
                push_violation(
                    out,
                    "INV-ACCENT",
                    screen,
                    palette.name(),
                    width,
                    format!("row {row_idx} unmapped raw RGB fg={fg_tok} bg={bg_tok} text={text:?}"),
                );
            }
            if tone == Tone::ModeOpen && !text.contains("OPEN") && !text.trim().is_empty() {
                push_violation(
                    out,
                    "INV-ACCENT",
                    screen,
                    palette.name(),
                    width,
                    format!("row {row_idx} ModeOpen used on non-OPEN text {text:?}"),
                );
            }
            if !is_decorative_only(text)
                && let Some(min_ratio) = contrast_threshold(tone)
            {
                let ratio = contrast_ratio(fg, bg);
                if ratio < min_ratio {
                    push_violation(
                        out,
                        "INV-CONTRAST",
                        screen,
                        palette.name(),
                        width,
                        format!(
                            "row {row_idx} {tone:?} on {:?}: {ratio:.2}:1 < {min_ratio:.1}:1 text={text:?}",
                            line.fill
                        ),
                    );
                }
            }
        }
    }
}

fn audit_alignment(
    screen: &str,
    width: usize,
    measure: Measure,
    rows: &[Line],
    opts: AuditOptions,
    out: &mut Vec<AuditViolation>,
) {
    if opts.check_status_right_edge && width >= 60 && rows.len() >= 2 {
        let (r0, r1) = (rows[0].text.trim_end(), rows[1].text.trim_end());
        if r0.contains("WK") && r1.contains("CTX") {
            let (end0, end1) = (text_cells(r0, measure), text_cells(r1, measure));
            if end0 != end1 || end0 != width {
                push_violation(
                    out,
                    "INV-ALIGN",
                    screen,
                    "all",
                    width,
                    format!(
                        "status shares right edge mismatch: WK={end0} CTX={end1} width={width}"
                    ),
                );
            }
        }
    }
    if opts.min_gutter_rows && rows.len() >= 2 {
        for (row_idx, line) in rows.iter().enumerate() {
            if line.text.contains('▪')
                && let Some(at) = line.text.find("WK")
            {
                let before = &line.text[..at];
                let gap = before.chars().rev().take_while(|&c| c == ' ').count();
                if !before.trim().is_empty() && gap < 2 {
                    push_violation(
                        out,
                        "INV-ALIGN",
                        screen,
                        "all",
                        width,
                        format!(
                            "row {row_idx} gutter before WK is {gap} < 2: {:?}",
                            line.text
                        ),
                    );
                }
            }
        }
    }
}

fn audit_keycaps(
    screen: &str,
    width: usize,
    rows: &[Line],
    keycap_row: Option<usize>,
    out: &mut Vec<AuditViolation>,
) {
    let Some(krow) = keycap_row else {
        return;
    };
    let Some(line) = rows.get(krow) else {
        return;
    };
    let trimmed = line.text.trim_end();
    if trimmed.ends_with("S-") || trimmed.ends_with("A-") || trimmed.ends_with('^') {
        push_violation(
            out,
            "INV-KEYCAP",
            screen,
            "all",
            width,
            format!("split modifier chord at end of key row: {trimmed:?}"),
        );
    }
    for banned in ["esc esc", "esc interrupt", "shift+tab", "ctrl+o", "ctrl+g"] {
        if trimmed.contains(banned) {
            push_violation(
                out,
                "INV-KEYCAP",
                screen,
                "all",
                width,
                format!("legacy lowercase keycap {banned:?} in key row: {trimmed:?}"),
            );
        }
    }
}

pub fn audit_frame(
    screen: &str,
    width: usize,
    measure: Measure,
    rows: &[Line],
    declared: &Declared<'_>,
    opts: AuditOptions,
    out: &mut Vec<AuditViolation>,
) {
    for finding in check(rows, width, measure, declared) {
        push_violation(
            out,
            "INV-GRID",
            screen,
            "all",
            width,
            format!("{finding:?}"),
        );
    }
    for palette in [Palette::ObsidianDark, Palette::CottonPaperLight] {
        audit_palette_runs(screen, width, rows, palette, out);
    }
    audit_alignment(screen, width, measure, rows, opts, out);
    audit_keycaps(screen, width, rows, opts.keycap_row, out);
    for (row_idx, line) in rows.iter().enumerate() {
        let plain = render_no_color(line);
        if plain.contains('\x1b') {
            push_violation(
                out,
                "INV-NO-COLOR",
                screen,
                "no-color",
                width,
                format!("row {row_idx} contains ESC byte under NO_COLOR: {plain:?}"),
            );
        }
    }
}

fn render_no_color(line: &Line) -> String {
    let mut out = String::with_capacity(line.text.len());
    for (_, text) in line_runs(line) {
        out.push_str(text);
    }
    out
}

fn status_no_color(mode: Mode, plan_left: u8, room: Room) -> Vec<String> {
    let fields = Fields {
        mode,
        plan: Some(Share {
            label: "weekly".into(),
            left: plan_left,
            instead: None,
            alone: false,
        }),
        context: Some(Share {
            label: "context".into(),
            left: 74,
            instead: None,
            alone: false,
        }),
        ..Fields::default()
    };
    let idle = Held::Prompt {
        working: false,
        rows: false,
    };
    status::lines(&fields, idle, None, room, 40)
        .into_iter()
        .map(|l| render_no_color(&l))
        .collect()
}

pub fn audit_no_color_distinguishability(measure: Measure, out: &mut Vec<AuditViolation>) {
    let modes = [Mode::Confirm, Mode::Auto, Mode::Flow, Mode::Open];
    for width in [60_usize, 100, 120] {
        let room = Room {
            width,
            measure,
            draw: Draw::Marks,
        };
        let rendered: Vec<String> = modes
            .iter()
            .map(|&mode| status_no_color(mode, 38, room).join("\n"))
            .collect();
        for i in 0..rendered.len() {
            for j in (i + 1)..rendered.len() {
                if rendered[i] == rendered[j] {
                    push_violation(
                        out,
                        "INV-NO-COLOR",
                        "status:modes",
                        "no-color",
                        width,
                        format!(
                            "modes {:?} and {:?} identical without colour",
                            modes[i], modes[j]
                        ),
                    );
                }
            }
        }
        let fine = status_no_color(Mode::Auto, 38, room);
        let low = status_no_color(Mode::Auto, 4, room);
        if !low[0].contains('!') || fine[0].contains('!') {
            push_violation(
                out,
                "INV-NO-COLOR",
                "status:low-share",
                "no-color",
                width,
                format!(
                    "low share missing `!` marker without colour: fine={:?} low={:?}",
                    fine[0], low[0]
                ),
            );
        }
    }
}
