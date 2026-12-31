//! Canonical semantic-token `.plate` snapshot encoder and surgical differ (#1923).
//!
//! Encodes finished frames as theme-independent semantic role runs (`fg/bg`)
//! paired with exact cell glyphs, so one `.plate` file covers both Obsidian
//! Graphite dark and Cotton Paper light without multiplying goldens per theme.
//! Any unmapped raw RGB colour is flagged inline as `!#rrggbb`.

use std::path::PathBuf;
use writfold_harness_view::line::{Fill, Line, Tone};

pub type Rgb = (u8, u8, u8);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Palette {
    ObsidianDark,
    CottonPaperLight,
}

impl Palette {
    pub fn name(self) -> &'static str {
        match self {
            Palette::ObsidianDark => "obsidian-dark",
            Palette::CottonPaperLight => "cotton-paper-light",
        }
    }

    pub fn canvas_bg(self) -> Rgb {
        match self {
            Palette::ObsidianDark => (0x13, 0x14, 0x17),
            Palette::CottonPaperLight => (0xFA, 0xFA, 0xFB),
        }
    }

    pub fn plain_fg(self) -> Rgb {
        match self {
            Palette::ObsidianDark => (0xE5, 0xE7, 0xEC),
            Palette::CottonPaperLight => (0x16, 0x18, 0x1D),
        }
    }

    pub fn strong_fg(self) -> Rgb {
        match self {
            Palette::ObsidianDark => (0xF5, 0xF6, 0xF9),
            Palette::CottonPaperLight => (0x16, 0x18, 0x1D),
        }
    }
}

/// Canonical semantic token name for a [`Tone`].
pub fn tone_token(tone: Tone) -> &'static str {
    match tone {
        Tone::Plain => "plain",
        Tone::Dim => "dim",
        Tone::Faint => "faint",
        Tone::Accent => "accent",
        Tone::Good => "good",
        Tone::Bad => "bad",
        Tone::Warn => "warn",
        Tone::Host => "host",
        Tone::Amber => "amber",
        Tone::Heat1 => "heat1",
        Tone::Heat2 => "heat2",
        Tone::Heat3 => "heat3",
        Tone::Strong => "strong",
        Tone::Code => "code",
        Tone::Subhead => "subhead",
        Tone::Slant => "slant",
        Tone::TabOpen => "tab_open",
        Tone::TabDanger => "tab_danger",
        Tone::TabWait => "tab_wait",
        Tone::TabYes => "tab_yes",
        Tone::TabNo => "tab_no",
        Tone::ModeOpen => "mode_open",
        Tone::SynText => "syn_text",
        Tone::SynComment => "syn_comment",
        Tone::SynKeyword => "syn_keyword",
        Tone::SynFunction => "syn_function",
        Tone::SynVariable => "syn_variable",
        Tone::SynString => "syn_string",
        Tone::SynNumber => "syn_number",
        Tone::SynType => "syn_type",
    }
}

/// Canonical semantic token name for a [`Fill`].
pub fn fill_token(fill: Fill) -> &'static str {
    match fill {
        Fill::None => "none",
        Fill::Band => "band",
        Fill::Added => "added",
        Fill::Removed => "removed",
        Fill::Focus => "focus",
    }
}

/// Resolve the painted `(fg_rgb, bg_rgb)` pair matching `apps/writfold-agent/src/theme/palette.rs`.
pub fn resolve_rgb(tone: Tone, fill: Fill, palette: Palette) -> (Rgb, Rgb) {
    let dark = palette == Palette::ObsidianDark;
    let (fill_bg, fill_fg) = match (fill, dark) {
        (Fill::None, _) => (palette.canvas_bg(), palette.plain_fg()),
        (Fill::Band, true) => ((0x1B, 0x1D, 0x22), (0xE5, 0xE7, 0xEC)),
        (Fill::Focus, true) => ((0x23, 0x26, 0x2E), (0xE5, 0xE7, 0xEC)),
        (Fill::Added, true) => ((0x16, 0x30, 0x22), (0xC3, 0xF0, 0xD4)),
        (Fill::Removed, true) => ((0x3D, 0x1C, 0x22), (0xFF, 0xCF, 0xD5)),
        (Fill::Band, false) => ((0xEF, 0xF1, 0xF5), (0x16, 0x18, 0x1D)),
        (Fill::Focus, false) => ((0xE4, 0xE8, 0xF0), (0x16, 0x18, 0x1D)),
        (Fill::Added, false) => ((0xE4, 0xF4, 0xEB), (0x13, 0x4B, 0x2B)),
        (Fill::Removed, false) => ((0xFC, 0xE6, 0xE9), (0x82, 0x15, 0x25)),
    };

    // Tab and mode pills paint their own foreground + background.
    if let Some((tab_bg, tab_fg)) = tab_rgb(tone, !dark) {
        return (tab_fg, tab_bg);
    }

    let diff = matches!(fill, Fill::Added | Fill::Removed);
    let fg = match (tone, dark) {
        (Tone::Plain | Tone::Slant, _) => fill_fg,
        (Tone::Strong, _) if fill == Fill::None => palette.strong_fg(),
        (Tone::Strong, _) => fill_fg,
        (Tone::SynText, _) if !diff => fill_fg,
        (Tone::SynComment, true) if diff => (0x8E, 0x94, 0xA3),
        (Tone::SynComment, false) if diff => (0x5C, 0x63, 0x70),
        (Tone::Dim | Tone::Subhead, true) => (0x85, 0x8B, 0x98),
        (Tone::Faint, true) => (0x50, 0x55, 0x62),
        (Tone::Accent, true) => (0xF0, 0x5D, 0x3B),
        (Tone::Good, true) => (0x4E, 0xC0, 0x7A),
        (Tone::Bad, true) => (0xF4, 0x58, 0x6A),
        (Tone::Warn, true) => (0xEA, 0xB6, 0x42),
        (Tone::Host, true) => (0x7E, 0x9E, 0xF0),
        (Tone::Amber | Tone::SynVariable, true) => (0xD4, 0xA3, 0x66),
        (Tone::Code, true) => (0x66, 0xC5, 0xDB),
        (Tone::Heat1, true) => (0x5A, 0x39, 0x2E),
        (Tone::Heat2, true) => (0x9C, 0x4E, 0x38),
        (Tone::Heat3, true) => (0xD9, 0x68, 0x48),
        (Tone::SynText, true) => (0xE5, 0xE7, 0xEC),
        (Tone::SynComment, true) => (0x6E, 0x74, 0x83),
        (Tone::SynKeyword, true) => (0xE3, 0x70, 0x80),
        (Tone::SynFunction, true) => (0x6E, 0xD9, 0x95),
        (Tone::SynString, true) => (0x89, 0xC9, 0x8E),
        (Tone::SynNumber, true) => (0xB3, 0x9B, 0xF0),
        (Tone::SynType, true) => (0x6A, 0xC4, 0xD8),
        (Tone::Dim | Tone::Subhead | Tone::SynComment, false) => (0x5C, 0x63, 0x70),
        (Tone::Faint, false) => (0x97, 0x9E, 0xAB),
        (Tone::Accent, false) => (0xBD, 0x32, 0x12),
        (Tone::Good, false) => (0x18, 0x71, 0x3E),
        (Tone::Bad, false) => (0xCA, 0x20, 0x36),
        (Tone::Warn, false) => (0x86, 0x5A, 0x00),
        (Tone::Host, false) => (0x35, 0x57, 0xC7),
        (Tone::Amber | Tone::SynVariable, false) => (0x92, 0x55, 0x10),
        (Tone::Code, false) => (0x1A, 0x6D, 0x82),
        (Tone::Heat1, false) => (0xE8, 0xC4, 0xB8),
        (Tone::Heat2, false) => (0xDC, 0x8A, 0x72),
        (Tone::Heat3, false) => (0xCE, 0x54, 0x32),
        (Tone::SynText, false) => (0x16, 0x18, 0x1D),
        (Tone::SynKeyword, false) => (0xB8, 0x22, 0x4A),
        (Tone::SynFunction, false) => (0x16, 0x57, 0x32),
        (Tone::SynString, false) => (0x25, 0x6E, 0x3E),
        (Tone::SynNumber, false) => (0x5D, 0x38, 0xBD),
        (Tone::SynType, false) => (0x18, 0x6A, 0x7E),
        (
            Tone::TabOpen
            | Tone::TabDanger
            | Tone::TabWait
            | Tone::TabYes
            | Tone::TabNo
            | Tone::ModeOpen,
            _,
        ) => fill_fg,
    };
    (fg, fill_bg)
}

fn tab_rgb(tone: Tone, paper: bool) -> Option<(Rgb, Rgb)> {
    match (tone, paper) {
        (Tone::TabOpen, false) => Some(((0xF0, 0x5D, 0x3B), (0x13, 0x14, 0x17))),
        (Tone::TabOpen, true) => Some(((0xBD, 0x32, 0x12), (0xFF, 0xFF, 0xFF))),
        (Tone::TabDanger, false) => Some(((0xF4, 0x58, 0x6A), (0x13, 0x14, 0x17))),
        (Tone::TabDanger, true) => Some(((0xCA, 0x20, 0x36), (0xFF, 0xFF, 0xFF))),
        (Tone::TabWait, false) => Some(((0x24, 0x27, 0x2F), (0xD5, 0xD8, 0xE0))),
        (Tone::TabWait, true) => Some(((0xE6, 0xE9, 0xF0), (0x16, 0x18, 0x1D))),
        (Tone::TabYes, false) => Some(((0x16, 0x30, 0x22), (0xC3, 0xF0, 0xD4))),
        (Tone::TabYes, true) => Some(((0xDC, 0xF1, 0xE5), (0x13, 0x4B, 0x2B))),
        (Tone::TabNo, false) => Some(((0x3D, 0x1C, 0x22), (0xFF, 0xCF, 0xD5))),
        (Tone::TabNo, true) => Some(((0xFC, 0xE6, 0xE9), (0x82, 0x15, 0x25))),
        (Tone::ModeOpen, false) => Some(((0xEA, 0xB6, 0x42), (0x13, 0x14, 0x17))),
        (Tone::ModeOpen, true) => Some(((0xEA, 0xB6, 0x42), (0x16, 0x18, 0x1D))),
        _ => None,
    }
}

/// Format an arbitrary RGB colour as a closed-palette semantic name or `!#rrggbb`
/// when it is not part of the closed palette.
pub fn encode_rgb_or_unmapped(rgb: Rgb, palette: Palette) -> String {
    const ALL_TONES: [Tone; 30] = [
        Tone::Plain,
        Tone::Dim,
        Tone::Faint,
        Tone::Accent,
        Tone::Good,
        Tone::Bad,
        Tone::Warn,
        Tone::Host,
        Tone::Amber,
        Tone::Heat1,
        Tone::Heat2,
        Tone::Heat3,
        Tone::Strong,
        Tone::Code,
        Tone::Subhead,
        Tone::Slant,
        Tone::TabOpen,
        Tone::TabDanger,
        Tone::TabWait,
        Tone::TabYes,
        Tone::TabNo,
        Tone::ModeOpen,
        Tone::SynText,
        Tone::SynComment,
        Tone::SynKeyword,
        Tone::SynFunction,
        Tone::SynVariable,
        Tone::SynString,
        Tone::SynNumber,
        Tone::SynType,
    ];
    for tone in ALL_TONES {
        let (fg, bg) = resolve_rgb(tone, Fill::None, palette);
        if fg == rgb || bg == rgb {
            return tone_token(tone).to_owned();
        }
    }
    for fill in [Fill::Band, Fill::Focus, Fill::Added, Fill::Removed] {
        let (fg, bg) = resolve_rgb(Tone::Plain, fill, palette);
        if fg == rgb || bg == rgb {
            return fill_token(fill).to_owned();
        }
    }
    format!("!#{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2)
}

/// Split a [`Line`] into contiguous `(tone, slice)` segments.
pub fn line_runs(line: &Line) -> Vec<(Tone, &str)> {
    let mut out = Vec::new();
    let mut tone = line.tone;
    let mut at = 0;
    for &(mark_at, next_tone) in &line.marks {
        let clamped = mark_at.min(line.text.len());
        if clamped > at
            && let Some(part) = line.text.get(at..clamped)
        {
            out.push((tone, part));
        }
        at = clamped;
        tone = next_tone;
    }
    if at < line.text.len()
        && let Some(tail) = line.text.get(at..)
    {
        out.push((tone, tail));
    }
    out
}

/// Encode a rendered frame as a canonical semantic-token `.plate` document.
pub fn encode_plate(width: usize, rows: &[Line]) -> String {
    let mut out = format!(
        "format=writfold-plate/1 width={width} rows={}\n=== GLYPHS ===\n",
        rows.len()
    );
    for line in rows {
        out.push_str(line.text.trim_end());
        out.push('\n');
    }
    out.push_str("=== TOKENS ===\n");
    for (idx, line) in rows.iter().enumerate() {
        let bg = fill_token(line.fill);
        let mut runs = Vec::new();
        for (tone, text) in line_runs(line) {
            if text.is_empty() {
                continue;
            }
            // Confirm both dark & light palettes resolve this tone within the closed palette.
            let (dark_fg, _) = resolve_rgb(tone, line.fill, Palette::ObsidianDark);
            let (light_fg, _) = resolve_rgb(tone, line.fill, Palette::CottonPaperLight);
            let dark_ok = !encode_rgb_or_unmapped(dark_fg, Palette::ObsidianDark).starts_with('!');
            let light_ok =
                !encode_rgb_or_unmapped(light_fg, Palette::CottonPaperLight).starts_with('!');
            let fg_label = if dark_ok && light_ok {
                tone_token(tone).to_owned()
            } else {
                format!("!#{:02x}{:02x}{:02x}", dark_fg.0, dark_fg.1, dark_fg.2)
            };
            let len = text.chars().count();
            runs.push(format!("{fg_label}/{bg}*{len}"));
        }
        if runs.is_empty() {
            out.push_str(&format!("{idx:02}: {}/{bg}*0\n", tone_token(line.tone)));
        } else {
            out.push_str(&format!("{idx:02}: {}\n", runs.join(" ")));
        }
    }
    out
}

/// Surgical `(row, col)` diff between two `.plate` snapshots.
pub fn diff_plates(expected: &str, actual: &str) -> String {
    let want: Vec<&str> = expected.lines().collect();
    let got: Vec<&str> = actual.lines().collect();
    let mut out = String::new();
    let mut shown = 0_usize;
    for row in 0..want.len().max(got.len()) {
        let a = want.get(row).copied().unwrap_or("<missing>");
        let b = got.get(row).copied().unwrap_or("<missing>");
        if a != b {
            let col = a
                .chars()
                .zip(b.chars())
                .position(|(x, y)| x != y)
                .unwrap_or_else(|| a.chars().count().min(b.chars().count()));
            out.push_str(&format!(
                "(row {}, col {}):\n  - {a}\n  + {b}\n",
                row + 1,
                col + 1
            ));
            shown += 1;
            if shown >= 12 {
                break;
            }
        }
    }
    out
}

/// Assert (or bless when `WRITFOLD_BLESS=1`) a semantic `.plate` golden under `tests/golden_plates/`.
pub fn assert_plate(name: &str, width: usize, rows: &[Line]) -> Result<(), String> {
    let got = encode_plate(width, rows);
    assert!(
        !got.contains("!#"),
        "plate {name} contains unmapped raw RGB colour:\n{got}"
    );
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden_plates");
    let path = dir.join(format!("{name}.plate"));
    if std::env::var_os("WRITFOLD_BLESS").is_some() {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(&path, &got).map_err(|e| e.to_string())?;
        return Ok(());
    }
    let want = std::fs::read_to_string(&path)
        .map_err(|e| format!("{}: {e} (run with WRITFOLD_BLESS=1)", path.display()))?;
    if want != got {
        return Err(format!(
            "plate {name} drifted:\n{}",
            diff_plates(&want, &got)
        ));
    }
    Ok(())
}
