//! The colours themselves, and the nearest one a terminal has
//! (docs/design/palette.md).
use super::Depth;
use writfold_harness_view::line::{Fill, Tone};

pub(super) const TONES: [Tone; 29] = [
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

/// A tone's colour, or `None` for the terminal's own foreground.
pub(super) fn rgb(tone: Tone) -> Option<(u8, u8, u8)> {
    match tone {
        Tone::Plain => None,
        Tone::Dim => Some((0x91, 0x8D, 0x84)),
        Tone::Faint => Some((0x66, 0x62, 0x5B)),
        Tone::Accent => Some((0xD9, 0x77, 0x57)),
        Tone::Good => Some((0x5D, 0xBB, 0x74)),
        Tone::Bad => Some((0xFF, 0x6B, 0x80)),
        Tone::Warn => Some((0xE5, 0xB4, 0x54)),
        Tone::Host => Some((0xA9, 0xB4, 0xF4)),
        Tone::Amber => Some((0xE8, 0xB9, 0x8A)),
        Tone::Strong
        | Tone::Slant
        | Tone::TabOpen
        | Tone::TabWait
        | Tone::TabYes
        | Tone::TabNo
        | Tone::ModeOpen => None,
        Tone::Code => Some((0x7C, 0xC4, 0xD0)),
        Tone::Subhead => Some((0x91, 0x8D, 0x84)),
        Tone::Heat1 => Some((0x6E, 0x54, 0x40)),
        Tone::Heat2 => Some((0xA0, 0x76, 0x53)),
        Tone::Heat3 => Some((0xC9, 0x9A, 0x6E)),
        // Code (docs/design/syntax.md). `SynText` is the rest of a row on a
        // diff's fill; elsewhere that text is `Plain`.
        Tone::SynText => Some((0xF8, 0xF8, 0xF2)),
        Tone::SynComment => Some((0x75, 0x71, 0x5E)),
        Tone::SynKeyword => Some((0xF9, 0x26, 0x72)),
        Tone::SynFunction => Some((0xA6, 0xE2, 0x2E)),
        Tone::SynVariable => Some((0xFD, 0x97, 0x1F)),
        Tone::SynString => Some((0xE6, 0xDB, 0x74)),
        Tone::SynNumber => Some((0xBE, 0x84, 0xFF)),
        Tone::SynType => Some((0x66, 0xD9, 0xEF)),
    }
}

/// The light table (docs/design/palette.md, "A light terminal"): the same
/// tones in the same hues, darkened until they have 4.5:1 on white. `Faint`
/// stays lighter than `Dim`, as chrome, and the calendar's steps run the
/// other way. A tone not listed is the same in both.
pub(super) fn paper_rgb(tone: Tone) -> Option<Rgb> {
    match tone {
        Tone::Dim | Tone::Subhead | Tone::SynComment => Some((0x77, 0x73, 0x6B)),
        Tone::Faint => Some((0xA3, 0x9E, 0x94)),
        Tone::Accent => Some((0xC2, 0x51, 0x2C)),
        Tone::Good => Some((0x37, 0x83, 0x49)),
        Tone::Bad => Some((0xD3, 0x23, 0x3F)),
        Tone::Warn => Some((0x98, 0x6D, 0x17)),
        Tone::Host => Some((0x53, 0x69, 0xE9)),
        Tone::Amber => Some((0xA6, 0x64, 0x21)),
        Tone::Code => Some((0x32, 0x7E, 0x8B)),
        Tone::Heat1 => Some((0xE3, 0xC3, 0xA4)),
        Tone::Heat2 => Some((0xCF, 0x9C, 0x6C)),
        Tone::Heat3 => Some((0xBA, 0x7C, 0x40)),
        Tone::SynKeyword => Some((0xC4, 0x16, 0x5C)),
        Tone::SynFunction => Some((0x4F, 0x7A, 0x10)),
        Tone::SynVariable => Some((0xA0, 0x5A, 0x00)),
        Tone::SynString => Some((0x7A, 0x6A, 0x00)),
        Tone::SynNumber => Some((0x7A, 0x3F, 0xD0)),
        Tone::SynType => Some((0x1F, 0x7A, 0x8C)),
        Tone::Plain
        | Tone::Strong
        | Tone::Slant
        | Tone::TabOpen
        | Tone::TabWait
        | Tone::TabYes
        | Tone::TabNo
        | Tone::ModeOpen
        | Tone::SynText => rgb(tone),
    }
}

/// Where the 256-colour step nearest to a light value is under 4.5:1 on
/// white: the darker step of the same hue.
pub(super) fn paper_step(tone: Tone) -> Option<u8> {
    match tone {
        Tone::Good => Some(28),
        Tone::Code | Tone::SynType => Some(24),
        Tone::SynFunction => Some(58),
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

/// A tab's background and its text, or none for a tone that is not a tab's
/// (docs/design/palette.md).
pub(super) fn tab_rgb(tone: Tone) -> Option<(Rgb, Rgb)> {
    match tone {
        Tone::TabOpen => Some(((0xD9, 0x77, 0x57), (0x1A, 0x19, 0x17))),
        Tone::TabWait => Some(((0x3B, 0x38, 0x32), (0xE8, 0xE4, 0xDA))),
        Tone::TabYes => Some(((0x1E, 0x3B, 0x28), (0xC9, 0xEF, 0xD2))),
        Tone::TabNo => Some(((0x4B, 0x23, 0x28), (0xFF, 0xD3, 0xD4))),
        Tone::ModeOpen => Some(((0xE5, 0xB4, 0x54), (0x1A, 0x19, 0x17))),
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
        | Tone::SynType => None,
    }
}

/// A tab's sequence: bold where it is open. Sixteen colours fill only the
/// open one, black on yellow.
pub(super) fn tab(depth: Depth, tone: Tone, (ground, text): (Rgb, Rgb)) -> String {
    let strong = matches!(tone, Tone::TabOpen | Tone::ModeOpen);
    let bold = if strong { "1" } else { "22" };
    match depth {
        Depth::None => String::new(),
        Depth::Ansi16 if tone == Tone::TabOpen => "\x1b[1;30;43m".to_owned(),
        Depth::Ansi16 if tone == Tone::ModeOpen => "\x1b[1;30;103m".to_owned(),
        Depth::Ansi16 => "\x1b[22;39m".to_owned(),
        Depth::True | Depth::Ansi256 => format!(
            "\x1b[{bold};{};{}m",
            color(depth, 3, text),
            color(depth, 4, ground)
        ),
    }
}

/// A fill's background, and the foreground plain text takes on it.
pub(super) fn fill_rgb(fill: Fill) -> Option<(Rgb, Rgb)> {
    match fill {
        Fill::None => None,
        Fill::Band | Fill::Focus => Some(((0x30, 0x2E, 0x2A), (0xE8, 0xE4, 0xDA))),
        Fill::Added => Some(((0x1E, 0x3B, 0x28), (0xC9, 0xEF, 0xD2))),
        Fill::Removed => Some(((0x4B, 0x23, 0x28), (0xFF, 0xD3, 0xD4))),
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
