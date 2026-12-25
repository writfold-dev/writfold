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

mod palette;

use palette::{FILLS, TONES, ansi16, color, fill_rgb, rgb, tab, tab_rgb};

/// How many colours the terminal shows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Depth {
    None,
    Ansi16,
    Ansi256,
    True,
}

/// Whether `COLORFGBG` (`fg;bg`, or `fg;other;bg`) names a light ground: white
/// or one of the bright colours but the grey of 8.
fn light_ground(value: &str) -> bool {
    let ground = value.rsplit(';').next().unwrap_or_default();
    matches!(ground.parse::<u8>(), Ok(7 | 9..=15))
}

/// The escape sequences for one terminal, built once.
#[derive(Clone, Debug)]
pub struct Theme {
    tones: Vec<String>,
    /// A fill's background, then plain text's foreground on it.
    fills: Vec<(String, String)>,
    pub ascii: bool,
    depth: Depth,
    comment_on_fill: String,
    /// The environment says the ground is light: code outside a diff's fill
    /// keeps the terminal's own colour, because the hues are a dark ground's.
    light: bool,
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
        let comment_on_fill = match depth {
            Depth::True | Depth::Ansi256 => {
                format!("\x1b[{}m", color(depth, 3, (0xA5, 0x9F, 0x85)))
            }
            Depth::Ansi16 | Depth::None => String::new(),
        };
        Theme {
            tones,
            fills,
            ascii,
            depth,
            comment_on_fill,
            light: false,
        }
    }

    /// The theme the environment asks for: `NO_COLOR`, `COLORTERM`,
    /// `TERM`, the locale, `WRITFOLD_ASCII=1` to force plain glyphs, and
    /// `COLORFGBG` where a terminal says its ground is light.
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
        let theme = Theme::new(depth, var("WRITFOLD_ASCII") == "1" || !utf8);
        Theme {
            light: light_ground(&var("COLORFGBG")),
            ..theme
        }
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

    /// The sequences of a run of `tone` on `fill`, after the fill's own
    /// background: the tone's, and what goes over it.
    pub fn run(&self, tone: Tone, fill: Fill) -> (&str, &str) {
        let (_, on_fill) = self.fill(fill);
        let diff = matches!(fill, Fill::Added | Fill::Removed);
        match tone {
            Tone::Plain | Tone::Strong | Tone::Slant => (self.tone(tone), on_fill),
            // Sixteen colours have no fill for a diff: its red or green text
            // is what says which it is, so code on it is not coloured.
            Tone::SynText
            | Tone::SynComment
            | Tone::SynKeyword
            | Tone::SynFunction
            | Tone::SynVariable
            | Tone::SynString
            | Tone::SynNumber
            | Tone::SynType
                if diff && self.depth == Depth::Ansi16 =>
            {
                (self.tone(Tone::Plain), on_fill)
            }
            // A comment's grey is lost on the red and the green.
            Tone::SynComment if diff && !self.comment_on_fill.is_empty() => {
                (self.tone(tone), self.comment_on_fill.as_str())
            }
            // Outside a diff the rest of a row keeps the terminal's own
            // foreground, which a light terminal can read.
            Tone::SynText if !diff => (self.tone(Tone::Plain), ""),
            Tone::SynComment
            | Tone::SynKeyword
            | Tone::SynFunction
            | Tone::SynVariable
            | Tone::SynString
            | Tone::SynNumber
            | Tone::SynType
                if !diff && self.light =>
            {
                (self.tone(Tone::Plain), "")
            }
            _ => (self.tone(tone), ""),
        }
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
    use super::{palette::nearest, *};

    #[test]
    fn a_light_ground_keeps_code_outside_a_diff_in_its_own_colour() {
        for (value, light) in [("0;15", true), ("0;default;7", true), ("15;0", false)] {
            assert_eq!(light_ground(value), light, "{value}");
        }
        assert!(!light_ground("") && !light_ground("12;8"));
        let theme = Theme {
            light: true,
            ..Theme::new(Depth::True, false)
        };
        let plain = theme.tone(Tone::Plain);
        assert_eq!(theme.run(Tone::SynKeyword, Fill::None).0, plain);
        assert_ne!(theme.run(Tone::SynKeyword, Fill::Added).0, plain);
    }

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
