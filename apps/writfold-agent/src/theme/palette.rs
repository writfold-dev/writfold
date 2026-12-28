//! The colours themselves, and the nearest one a terminal has
//! (docs/design/palette.md, Crisp Swiss Grid).
use super::Depth;
use writfold_harness_view::line::{Fill, Tone};

pub(super) const TONES: [Tone; 30] = [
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

pub(super) const FILLS: [Fill; 5] = [
    Fill::None,
    Fill::Band,
    Fill::Added,
    Fill::Removed,
    Fill::Focus,
];

/// A colour as red, green and blue.
pub(super) type Rgb = (u8, u8, u8);

/// The dark table (Obsidian Graphite `#131417` canvas): a tone's colour, or
/// `None` for the terminal's own foreground.
pub(super) fn rgb(tone: Tone) -> Option<(u8, u8, u8)> {
    match tone {
        Tone::Plain => None,
        Tone::Dim | Tone::Subhead => Some((0x85, 0x8B, 0x98)),
        Tone::Faint => Some((0x50, 0x55, 0x62)),
        Tone::Accent => Some((0xF0, 0x5D, 0x3B)),
        Tone::Good => Some((0x4E, 0xC0, 0x7A)),
        Tone::Bad => Some((0xF4, 0x58, 0x6A)),
        Tone::Warn => Some((0xEA, 0xB6, 0x42)),
        Tone::Host => Some((0x7E, 0x9E, 0xF0)),
        Tone::Amber => Some((0xD4, 0xA3, 0x66)),
        Tone::Strong
        | Tone::Slant
        | Tone::TabOpen
        | Tone::TabDanger
        | Tone::TabWait
        | Tone::TabYes
        | Tone::TabNo
        | Tone::ModeOpen => None,
        Tone::Code => Some((0x66, 0xC5, 0xDB)),
        Tone::Heat1 => Some((0x5A, 0x39, 0x2E)),
        Tone::Heat2 => Some((0x9C, 0x4E, 0x38)),
        Tone::Heat3 => Some((0xD9, 0x68, 0x48)),
        // Desaturated Swiss syntax (docs/design/syntax.md). `SynText` is the
        // rest of a row on a diff's fill; elsewhere that text is `Plain`.
        Tone::SynText => Some((0xE5, 0xE7, 0xEC)),
        Tone::SynComment => Some((0x6E, 0x74, 0x83)),
        Tone::SynKeyword => Some((0xE3, 0x70, 0x80)),
        Tone::SynFunction => Some((0x6E, 0xD9, 0x95)),
        Tone::SynVariable => Some((0xD4, 0xA3, 0x66)),
        Tone::SynString => Some((0x89, 0xC9, 0x8E)),
        Tone::SynNumber => Some((0xB3, 0x9B, 0xF0)),
        Tone::SynType => Some((0x6A, 0xC4, 0xD8)),
    }
}

/// The light table (Cotton Paper `#FAFAFB` canvas; docs/design/palette.md):
/// the same tones in the same hues, darkened until every word tone reaches
/// 4.5:1 on white. `Faint` stays lighter than `Dim`, as chrome, and the
/// calendar's heat steps run the other way.
pub(super) fn paper_rgb(tone: Tone) -> Option<Rgb> {
    match tone {
        Tone::Dim | Tone::Subhead | Tone::SynComment => Some((0x5C, 0x63, 0x70)),
        Tone::Faint => Some((0x97, 0x9E, 0xAB)),
        Tone::Accent => Some((0xC8, 0x39, 0x18)),
        Tone::Good => Some((0x1E, 0x7A, 0x45)),
        Tone::Bad => Some((0xCA, 0x20, 0x36)),
        Tone::Warn => Some((0x94, 0x64, 0x00)),
        Tone::Host => Some((0x35, 0x57, 0xC7)),
        Tone::Amber => Some((0x9A, 0x5B, 0x14)),
        Tone::Code => Some((0x1A, 0x6D, 0x82)),
        Tone::Heat1 => Some((0xE8, 0xC4, 0xB8)),
        Tone::Heat2 => Some((0xDC, 0x8A, 0x72)),
        Tone::Heat3 => Some((0xCE, 0x54, 0x32)),
        Tone::SynText => Some((0x16, 0x18, 0x1D)),
        Tone::SynKeyword => Some((0xB8, 0x22, 0x4A)),
        Tone::SynFunction => Some((0x16, 0x57, 0x32)),
        Tone::SynVariable => Some((0x9A, 0x5B, 0x14)),
        Tone::SynString => Some((0x25, 0x6E, 0x3E)),
        Tone::SynNumber => Some((0x5D, 0x38, 0xBD)),
        Tone::SynType => Some((0x18, 0x6A, 0x7E)),
        Tone::Plain
        | Tone::Strong
        | Tone::Slant
        | Tone::TabOpen
        | Tone::TabDanger
        | Tone::TabWait
        | Tone::TabYes
        | Tone::TabNo
        | Tone::ModeOpen => rgb(tone),
    }
}

/// Where the 256-colour step nearest to a light value is under 4.5:1 on
/// white (or snaps to neutral grey): the darker hue step on white.
pub(super) fn paper_step(tone: Tone) -> Option<u8> {
    match tone {
        Tone::Accent => Some(130),
        Tone::SynFunction => Some(22),
        _ => None,
    }
}

/// Sixteen colours on a light ground: the bright ones are lost on white.
pub(super) fn paper_ansi16(tone: Tone) -> &'static str {
    match ansi16(tone) {
        "91" => "31",
        "93" => "33",
        "94" => "34",
        "95" => "35",
        other => other,
    }
}

/// A tab's background and its text, for the dark or native light-paper
/// table, or none for a tone that is not a tab's (docs/design/palette.md).
pub(super) fn tab_rgb(tone: Tone, paper: bool) -> Option<(Rgb, Rgb)> {
    match (tone, paper) {
        (Tone::TabOpen, false) => Some(((0xF0, 0x5D, 0x3B), (0x13, 0x14, 0x17))),
        (Tone::TabOpen, true) => Some(((0xC8, 0x39, 0x18), (0xFF, 0xFF, 0xFF))),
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
        (
            Tone::Plain
            | Tone::Dim
            | Tone::Faint
            | Tone::Accent
            | Tone::Good
            | Tone::Bad
            | Tone::Warn
            | Tone::Host
            | Tone::Amber
            | Tone::Heat1
            | Tone::Heat2
            | Tone::Heat3
            | Tone::Code
            | Tone::Subhead
            | Tone::Slant
            | Tone::Strong
            | Tone::SynText
            | Tone::SynComment
            | Tone::SynKeyword
            | Tone::SynFunction
            | Tone::SynVariable
            | Tone::SynString
            | Tone::SynNumber
            | Tone::SynType,
            _,
        ) => None,
    }
}

/// A tab's sequence: bold where it is open. Sixteen colours fill only the
/// active tabs (yellow, crimson for danger, bright yellow for open mode).
pub(super) fn tab(depth: Depth, tone: Tone, (ground, text): (Rgb, Rgb)) -> String {
    let strong = matches!(tone, Tone::TabOpen | Tone::TabDanger | Tone::ModeOpen);
    let bold = if strong { "1" } else { "22" };
    match depth {
        Depth::None => String::new(),
        Depth::Ansi16 if tone == Tone::TabOpen => "\x1b[1;30;43m".to_owned(),
        Depth::Ansi16 if tone == Tone::TabDanger => "\x1b[1;97;41m".to_owned(),
        Depth::Ansi16 if tone == Tone::ModeOpen => "\x1b[1;30;103m".to_owned(),
        Depth::Ansi16 => "\x1b[22;39m".to_owned(),
        Depth::True | Depth::Ansi256 => format!(
            "\x1b[{bold};{};{}m",
            color(depth, 3, text),
            color(depth, 4, ground)
        ),
    }
}

/// A fill's background, and the foreground plain text takes on it, for the
/// dark or native light-paper table.
pub(super) fn fill_rgb(fill: Fill, paper: bool) -> Option<(Rgb, Rgb)> {
    match (fill, paper) {
        (Fill::None, _) => None,
        (Fill::Band, false) => Some(((0x1B, 0x1D, 0x22), (0xE5, 0xE7, 0xEC))),
        (Fill::Focus, false) => Some(((0x23, 0x26, 0x2E), (0xE5, 0xE7, 0xEC))),
        (Fill::Added, false) => Some(((0x16, 0x30, 0x22), (0xC3, 0xF0, 0xD4))),
        (Fill::Removed, false) => Some(((0x3D, 0x1C, 0x22), (0xFF, 0xCF, 0xD5))),
        (Fill::Band, true) => Some(((0xEF, 0xF1, 0xF5), (0x16, 0x18, 0x1D))),
        (Fill::Focus, true) => Some(((0xE4, 0xE8, 0xF0), (0x16, 0x18, 0x1D))),
        (Fill::Added, true) => Some(((0xE4, 0xF4, 0xEB), (0x13, 0x4B, 0x2B))),
        (Fill::Removed, true) => Some(((0xFC, 0xE6, 0xE9), (0x82, 0x15, 0x25))),
    }
}

pub(super) fn ansi16(tone: Tone) -> &'static str {
    match tone {
        Tone::Plain => "39",
        Tone::Dim | Tone::Faint => "90",
        Tone::Accent | Tone::Amber | Tone::Heat1 | Tone::Heat2 | Tone::Heat3 => "33",
        Tone::Good => "32",
        Tone::Bad => "91",
        Tone::Warn => "93",
        Tone::Host => "94",
        Tone::Strong
        | Tone::Slant
        | Tone::TabOpen
        | Tone::TabDanger
        | Tone::TabWait
        | Tone::TabYes
        | Tone::TabNo
        | Tone::ModeOpen => "39",
        Tone::Code => "36",
        Tone::Subhead => "90",
        Tone::SynText => "39",
        Tone::SynComment => "90",
        Tone::SynKeyword => "35",
        Tone::SynFunction => "32",
        Tone::SynVariable => "33",
        Tone::SynString => "93",
        Tone::SynNumber => "95",
        Tone::SynType => "36",
    }
}

/// The xterm 256-colour index nearest to a colour: the 6×6×6 cube or the
/// 24-step grey ramp, whichever is closer.
pub fn nearest(color: (u8, u8, u8)) -> u8 {
    const STEPS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    let level = |c: u8| {
        (0..6_u8)
            .min_by_key(|i| {
                STEPS
                    .get(usize::from(*i))
                    .map_or(u16::MAX, |s| s.abs_diff(c).into())
            })
            .unwrap_or(0)
    };
    let (r, g, b) = color;
    let (lr, lg, lb) = (level(r), level(g), level(b));
    let at = |l: u8| i32::from(STEPS.get(usize::from(l)).copied().unwrap_or(0));
    let cube = 16 + 36 * lr + 6 * lg + lb;
    let mean = (u16::from(r) + u16::from(g) + u16::from(b)) / 3;
    let grey_step = u8::try_from((mean.saturating_sub(3) / 10).min(23)).unwrap_or(23);
    let grey = i32::from(8 + 10 * grey_step);
    let distance = |x: i32, y: i32, z: i32| {
        let d = |a: u8, b: i32| (i32::from(a) - b).pow(2);
        d(r, x) + d(g, y) + d(b, z)
    };
    if distance(grey, grey, grey) < distance(at(lr), at(lg), at(lb)) {
        232 + grey_step
    } else {
        cube
    }
}

pub(super) fn color(depth: Depth, ground: u8, (r, g, b): (u8, u8, u8)) -> String {
    match depth {
        Depth::True => format!("{ground}8;2;{r};{g};{b}"),
        Depth::Ansi256 => format!("{ground}8;5;{}", nearest((r, g, b))),
        Depth::Ansi16 | Depth::None => String::new(),
    }
}

/// The sequence of every fill, from the dark table or the native light-paper one.
pub(super) fn fills(depth: Depth, paper: bool) -> Vec<(String, String)> {
    FILLS
        .iter()
        .map(|fill| match (depth, fill_rgb(*fill, paper)) {
            (Depth::None, _) | (_, None) => (String::new(), String::new()),
            (Depth::Ansi16, Some(_)) => match fill {
                Fill::Added => (String::new(), "\x1b[32m".to_owned()),
                Fill::Removed => (String::new(), "\x1b[31m".to_owned()),
                _ if paper => ("\x1b[47m".to_owned(), "\x1b[30m".to_owned()),
                _ => ("\x1b[100m".to_owned(), "\x1b[97m".to_owned()),
            },
            (_, Some((bg, fg))) => (
                format!("\x1b[{}m", color(depth, 4, bg)),
                format!("\x1b[{}m", color(depth, 3, fg)),
            ),
        })
        .collect()
}

/// Comment colour on a diff's fill: raised slightly on dark red/green, and
/// crisp slate on light-paper diff tints.
pub(super) fn comment_on_fill(depth: Depth, paper: bool) -> String {
    let shade = if paper {
        (0x5C, 0x63, 0x70)
    } else {
        (0x8E, 0x94, 0xA3)
    };
    match depth {
        Depth::True | Depth::Ansi256 => format!("\x1b[{}m", color(depth, 3, shade)),
        Depth::Ansi16 | Depth::None => String::new(),
    }
}
