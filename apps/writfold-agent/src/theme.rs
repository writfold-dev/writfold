//! What a tone and a fill look like on this terminal.
//!
//! The palette is the one on writfold.dev's harness screens: a coral
//! accent, green results, pink-red refusals, a yellow `next:`, periwinkle
//! for what the harness did itself. A terminal with 24-bit colour gets it
//! exactly; one with 256 colours gets the nearest cube or grey; one with
//! 16 gets the named colours; `NO_COLOR` gets none. Plain text keeps the
//! terminal's own foreground, so a light terminal stays readable.
//!
//! Every escape sequence is built once, here, so painting a row is copying
//! strings. The choice is made from the environment at start and never
//! changes, so one session paints the same bytes for the same frame.
use unicode_width::UnicodeWidthChar;
use writfold_harness_view::markdown::Draw;
use writfold_harness_view::usage::Cells;
use writfold_harness_view::{
    glyph, inert,
    layout::Measure,
    line::{Fill, Tone},
    tab,
};

/// How many colours the terminal shows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Depth {
    None,
    Ansi16,
    Ansi256,
    True,
}

const TONES: [Tone; 21] = [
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
];

const FILLS: [Fill; 5] = [
    Fill::None,
    Fill::Band,
    Fill::Added,
    Fill::Removed,
    Fill::Focus,
];

/// A colour as red, green and blue.
type Rgb = (u8, u8, u8);

/// A tone's colour, or `None` for the terminal's own foreground.
fn rgb(tone: Tone) -> Option<(u8, u8, u8)> {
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
    }
}

/// A tab's background and its text, or none for a tone that is not a tab's
/// (docs/design/palette.md).
fn tab_rgb(tone: Tone) -> Option<(Rgb, Rgb)> {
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
        | Tone::Strong => None,
    }
}

/// A tab's sequence: bold where it is open. Sixteen colours fill only the
/// open one, black on yellow.
fn tab(depth: Depth, tone: Tone, (ground, text): (Rgb, Rgb)) -> String {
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
fn fill_rgb(fill: Fill) -> Option<(Rgb, Rgb)> {
    match fill {
        Fill::None => None,
        Fill::Band | Fill::Focus => Some(((0x30, 0x2E, 0x2A), (0xE8, 0xE4, 0xDA))),
        Fill::Added => Some(((0x1E, 0x3B, 0x28), (0xC9, 0xEF, 0xD2))),
        Fill::Removed => Some(((0x4B, 0x23, 0x28), (0xFF, 0xD3, 0xD4))),
    }
}

fn ansi16(tone: Tone) -> &'static str {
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

fn color(depth: Depth, ground: u8, (r, g, b): (u8, u8, u8)) -> String {
    match depth {
        Depth::True => format!("{ground}8;2;{r};{g};{b}"),
        Depth::Ansi256 => format!("{ground}8;5;{}", nearest((r, g, b))),
        Depth::Ansi16 | Depth::None => String::new(),
    }
}

/// The escape sequences for one terminal, built once.
#[derive(Clone, Debug)]
pub struct Theme {
    tones: Vec<String>,
    /// A fill's background, then plain text's foreground on it.
    fills: Vec<(String, String)>,
    pub ascii: bool,
    depth: Depth,
}

impl Theme {
    /// Whether a word can stand on a fill: sixteen colours have none for it.
    pub fn filled(&self) -> bool {
        matches!(self.depth, Depth::True | Depth::Ansi256)
    }

    pub fn new(depth: Depth, ascii: bool) -> Self {
        let tones = TONES
            .iter()
            .map(|tone| {
                if let Some(colours) = tab_rgb(*tone) {
                    return tab(depth, *tone, colours);
                }
                let weight = match tone {
                    Tone::Strong | Tone::Subhead => "1",
                    // Slant is ended by the painter: no other tone sets it.
                    Tone::Slant => "22;3",
                    _ => "22",
                };
                let fg = match (depth, rgb(*tone)) {
                    (Depth::None, _) => return String::new(),
                    // Bold in the terminal's own foreground: bright white
                    // would vanish on a light terminal.
                    (_, _) if *tone == Tone::Strong => "39".to_owned(),
                    (Depth::Ansi16, _) => ansi16(*tone).to_owned(),
                    (_, None) => "39".to_owned(),
                    (_, Some(rgb)) => color(depth, 3, rgb),
                };
                format!("\x1b[{weight};{fg}m")
            })
            .collect();
        let fills = FILLS
            .iter()
            .map(|fill| match (depth, fill_rgb(*fill)) {
                (Depth::None, _) | (_, None) => (String::new(), String::new()),
                (Depth::Ansi16, Some(_)) => match fill {
                    Fill::Added => (String::new(), "\x1b[32m".to_owned()),
                    Fill::Removed => (String::new(), "\x1b[31m".to_owned()),
                    _ => ("\x1b[100m".to_owned(), "\x1b[97m".to_owned()),
                },
                (_, Some((bg, fg))) => (
                    format!("\x1b[{}m", color(depth, 4, bg)),
                    format!("\x1b[{}m", color(depth, 3, fg)),
                ),
            })
            .collect();
        Theme {
            tones,
            fills,
            ascii,
            depth,
        }
    }

    /// The theme the environment asks for: `NO_COLOR`, `COLORTERM`,
    /// `TERM`, the locale, and `WRITFOLD_ASCII=1` to force plain glyphs.
    pub fn detect() -> Self {
        let var = |name: &str| std::env::var(name).unwrap_or_default();
        let term = var("TERM");
        let depth = if !var("NO_COLOR").is_empty() || term == "dumb" {
            Depth::None
        } else if matches!(var("COLORTERM").as_str(), "truecolor" | "24bit") {
            Depth::True
        } else if term.contains("256color") {
            Depth::Ansi256
        } else {
            Depth::Ansi16
        };
        let locale = ["LC_ALL", "LC_CTYPE", "LANG"]
            .iter()
            .map(|name| var(name))
            .find(|value| !value.is_empty());
        let utf8 = locale.is_none_or(|value| {
            let value = value.to_ascii_lowercase();
            value.contains("utf-8") || value.contains("utf8")
        });
        Theme::new(depth, var("WRITFOLD_ASCII") == "1" || !utf8)
    }

    /// How the model's markdown is drawn: without attributes the marks a
    /// tone would replace stay (#910).
    pub fn draw(&self, markdown: bool) -> Draw {
        let bold = self.tones.iter().any(|tone| !tone.is_empty());
        match (markdown, bold) {
            (false, _) => Draw::Written,
            (true, false) => Draw::Marks,
            (true, true) => Draw::Full,
        }
    }

    /// How a day of the `/usage` calendar is drawn: tones only where four
    /// steps of one hue can be told apart, and digits without UTF-8.
    pub fn cells(&self) -> Cells {
        match (self.ascii, self.depth) {
            (true, _) => Cells::Digits,
            (false, Depth::True | Depth::Ansi256) => Cells::Tones,
            (false, Depth::Ansi16 | Depth::None) => Cells::Bars,
        }
    }

    /// Whether nothing is coloured: a box then brackets its open tab.
    pub fn colourless(&self) -> bool {
        self.tones.iter().all(String::is_empty)
    }

    /// How this terminal measures a character: by what is painted.
    pub fn measure(&self) -> Measure {
        if self.ascii { ascii_cells } else { cells }
    }

    /// `text` as this terminal shows it: glyphs mapped when it is ASCII.
    pub fn text(&self, text: &str) -> String {
        if self.ascii {
            glyph::plain_text(text)
        } else {
            text.to_owned()
        }
    }

    pub fn tone(&self, tone: Tone) -> &str {
        let index = TONES.iter().position(|t| *t == tone).unwrap_or(0);
        self.tones.get(index).map_or("", String::as_str)
    }

    /// A fill's background, and plain text's foreground on it.
    pub fn fill(&self, fill: Fill) -> (&str, &str) {
        let index = FILLS.iter().position(|f| *f == fill).unwrap_or(0);
        self.fills
            .get(index)
            .map_or(("", ""), |(bg, fg)| (bg.as_str(), fg.as_str()))
    }
}

/// A row's text as it goes to the terminal: the cells of a tab are spaces,
/// and whatever a terminal would act on that its source did not name is a
/// replacement mark. In a debug build with `WRITFOLD_NET_LOG` set such a row
/// is written to that file too: the terminal scripts fail on one, so a
/// source that draws raw text is found.
pub fn painted(row: &str) -> std::borrow::Cow<'_, str> {
    if cfg!(debug_assertions) && row.contains(inert::acts) {
        caught(row);
    }
    tab::shown(row)
}

fn caught(row: &str) {
    use std::io::Write as _;
    let Some(log) = std::env::var_os("WRITFOLD_NET_LOG") else {
        return;
    };
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log);
    // The check is the script's: a log that cannot be written is its loss.
    if let Ok(mut file) = file
        && writeln!(file, "{}", inert::written(inert::Rule::Whole, row)).is_err()
    {}
}

/// Text written to a stream and not painted (`--prompt`, `--script`, the
/// demo and `/usage`): line by line, each as [`painted`] and in the glyphs
/// of `theme`.
pub fn write_line(out: &mut impl std::io::Write, theme: &Theme, text: &str) -> std::io::Result<()> {
    for line in text.split('\n') {
        writeln!(out, "{}", theme.text(&painted(line)))?;
    }
    Ok(())
}

/// The width of one character in cells.
pub fn cells(letter: char) -> usize {
    letter.width().unwrap_or(0)
}

/// The width of one character once a glyph is written as its ASCII
/// fallback: rows are laid out by what is painted.
pub fn ascii_cells(letter: char) -> usize {
    glyph::mapped_cells(letter).unwrap_or_else(|| cells(letter))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_256_colour_is_the_cube_or_the_grey() {
        assert_eq!(nearest((0xD9, 0x77, 0x57)), 173);
        assert_eq!(nearest((0, 0, 0)), 16);
        assert_eq!(nearest((0x30, 0x2E, 0x2A)), 236);
    }

    #[test]
    fn no_colour_writes_no_escape() {
        let theme = Theme::new(Depth::None, false);
        assert_eq!(theme.tone(Tone::Accent), "");
        assert_eq!(theme.fill(Fill::Band), ("", ""));
    }

    #[test]
    fn plain_text_keeps_the_terminal_foreground() {
        let theme = Theme::new(Depth::True, false);
        assert_eq!(theme.tone(Tone::Plain), "\x1b[22;39m");
        assert_eq!(theme.tone(Tone::Accent), "\x1b[22;38;2;217;119;87m");
        assert_eq!(theme.tone(Tone::Strong), "\x1b[1;39m");
    }

    #[test]
    fn the_tones_of_the_models_text() {
        let paint = |depth, tone| Theme::new(depth, false).tone(tone).to_owned();
        assert_eq!(paint(Depth::True, Tone::Code), "\x1b[22;38;2;124;196;208m");
        assert_eq!(paint(Depth::Ansi256, Tone::Code), "\x1b[22;38;5;116m");
        assert_eq!(paint(Depth::Ansi16, Tone::Code), "\x1b[22;36m");
        assert_eq!(
            paint(Depth::True, Tone::Subhead),
            "\x1b[1;38;2;145;141;132m"
        );
        assert_eq!(paint(Depth::True, Tone::Slant), "\x1b[22;3;39m");
        assert_eq!(paint(Depth::None, Tone::Slant), "");
    }

    /// An emoji is two cells wherever a layout measures it (#948).
    #[test]
    fn an_emoji_is_two_cells() {
        assert_eq!((cells('✅'), ascii_cells('✅')), (2, 2));
    }

    #[test]
    fn an_ascii_terminal_measures_what_it_paints() {
        assert_eq!(ascii_cells('↓'), 4);
        assert_eq!(ascii_cells('→'), 2);
        assert_eq!(ascii_cells('·'), 1);
        assert_eq!(ascii_cells('界'), 2);
        assert_eq!(Theme::new(Depth::None, true).text("↑↓ …"), "up/down ~");
        assert_eq!(Theme::new(Depth::None, false).text("↑↓ …"), "↑↓ …");
    }

    /// Sixteen colours and `NO_COLOR` draw bars, so no tone of heat is
    /// folded into another; no UTF-8 draws digits (#884).
    #[test]
    fn a_day_is_drawn_by_what_the_terminal_can_tell_apart() {
        for (depth, cells) in [
            (Depth::True, Cells::Tones),
            (Depth::Ansi256, Cells::Tones),
            (Depth::Ansi16, Cells::Bars),
            (Depth::None, Cells::Bars),
        ] {
            assert_eq!(Theme::new(depth, false).cells(), cells, "{depth:?}");
            assert_eq!(Theme::new(depth, true).cells(), Cells::Digits);
        }
    }
}
