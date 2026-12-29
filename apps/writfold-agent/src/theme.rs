//! What a tone and a fill look like on this terminal.
//!
//! The palette is Writfold's Crisp Swiss Grid (docs/design/palette.md):
//! Signal Orange accent on Obsidian Graphite dark or Cotton Paper light,
//! emerald results, crimson refusals and danger tabs, ochre warnings, cool
//! host blue. A terminal with 24-bit colour gets it exactly; one with 256
//! colours gets the nearest cube or grey; one with 16 gets the named
//! colours; `NO_COLOR` gets none. Plain text keeps the terminal's own
//! foreground. `[screen] theme = "light"` paints tones, fills and tabs from
//! the Cotton Paper table with ≥ 4.5:1 contrast on white.
//!
//! Every escape sequence is built once, here, so painting a row is copying
//! strings. The choice is made from the environment at start and never
//! changes, so one session paints the same bytes for the same frame.
use unicode_width::UnicodeWidthChar;
use writfold_harness_view::cells::{Draw, Measure};
use writfold_harness_view::usage::Cells;
use writfold_harness_view::{
    glyph, inert,
    line::{Fill, Tone},
    tab,
};

mod palette;

use palette::{
    FILLS, TONES, ansi16, color, comment_on_fill, fills, paper_ansi16, paper_rgb, paper_step, rgb,
    tab, tab_rgb,
};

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
    /// The dark table: the tones of a dark terminal, and of text on a fill.
    tones: Vec<String>,
    /// The light table, where the operator chose it.
    paper: Option<Vec<String>>,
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

    pub fn depth(&self) -> Depth {
        self.depth
    }

    pub fn is_paper(&self) -> bool {
        self.paper.is_some()
    }

    pub fn new(depth: Depth, ascii: bool) -> Self {
        Theme {
            tones: tones(depth, false),
            paper: None,
            fills: fills(depth, false),
            ascii,
            depth,
            comment_on_fill: comment_on_fill(depth, false),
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

    /// The same terminal, painted from the light Cotton Paper table (tones,
    /// fills and tabs) when `light`.
    pub fn on_paper(self, light: bool) -> Self {
        let depth = self.depth;
        Theme {
            paper: light.then(|| tones(depth, true)),
            fills: fills(depth, light),
            comment_on_fill: comment_on_fill(depth, light),
            ..self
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
        of(self.paper.as_ref().unwrap_or(&self.tones), tone)
    }

    /// The sequences of a run of `tone` on `fill`, after the fill's own
    /// background: the tone's, and what goes over it.
    pub fn run(&self, tone: Tone, fill: Fill) -> (&str, &str) {
        let (_, on_fill) = self.fill(fill);
        // Native light-paper fills take light-table tones; dark fills take
        // dark-table tones, so `self.tone` matches the fill in both tables.
        let ink = |tone| self.tone(tone);
        let diff = matches!(fill, Fill::Added | Fill::Removed);
        match tone {
            Tone::Plain | Tone::Strong | Tone::Slant => (ink(tone), on_fill),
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
                (ink(Tone::Plain), on_fill)
            }
            // A comment's grey is lost on the red and the green.
            Tone::SynComment if diff && !self.comment_on_fill.is_empty() => {
                (ink(tone), self.comment_on_fill.as_str())
            }
            // Outside a diff the rest of a row keeps the terminal's own
            // foreground, which a light terminal can read.
            Tone::SynText if !diff => (ink(Tone::Plain), ""),
            Tone::SynComment
            | Tone::SynKeyword
            | Tone::SynFunction
            | Tone::SynVariable
            | Tone::SynString
            | Tone::SynNumber
            | Tone::SynType
                if !diff && self.light && self.paper.is_none() =>
            {
                (ink(Tone::Plain), "")
            }
            _ => (ink(tone), ""),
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

/// The sequence of every tone, from the dark table or the light one.
fn tones(depth: Depth, paper: bool) -> Vec<String> {
    TONES
        .iter()
        .map(|tone| {
            if let Some(colours) = tab_rgb(*tone, paper) {
                return tab(depth, *tone, colours);
            }
            let weight = match tone {
                Tone::Strong | Tone::Subhead => "1",
                // Slant is ended by the painter: no other tone sets it.
                Tone::Slant => "22;3",
                _ => "22",
            };
            let shade = if paper { paper_rgb(*tone) } else { rgb(*tone) };
            let fg = match (depth, shade) {
                (Depth::None, _) => return String::new(),
                // Bold in the terminal's own foreground: bright white
                // would vanish on a light terminal.
                (_, _) if *tone == Tone::Strong => "39".to_owned(),
                (Depth::Ansi16, _) if paper => paper_ansi16(*tone).to_owned(),
                (Depth::Ansi16, _) => ansi16(*tone).to_owned(),
                (_, None) => "39".to_owned(),
                (Depth::Ansi256, Some(shade)) => match paper_step(*tone).filter(|_| paper) {
                    Some(step) => format!("38;5;{step}"),
                    None => color(depth, 3, shade),
                },
                (_, Some(rgb)) => color(depth, 3, rgb),
            };
            format!("\x1b[{weight};{fg}m")
        })
        .collect()
}

fn of(table: &[String], tone: Tone) -> &str {
    let index = TONES.iter().position(|t| *t == tone).unwrap_or(0);
    table.get(index).map_or("", String::as_str)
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
        assert_eq!(nearest((0xF0, 0x5D, 0x3B)), 203);
        assert_eq!(nearest((0, 0, 0)), 16);
        assert_eq!(nearest((0x1B, 0x1D, 0x22)), 234);
    }

    /// The contrast of a colour against white (WCAG 2).
    fn on_white((r, g, b): (u8, u8, u8)) -> f64 {
        let linear = |c: u8| {
            let c = f64::from(c) / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let light = 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
        1.05 / (light + 0.05)
    }

    /// The colour of a step of the 256-colour cube or grey ramp.
    fn stepped(index: u8) -> (u8, u8, u8) {
        if index >= 232 {
            let grey = 8 + 10 * (index - 232);
            return (grey, grey, grey);
        }
        let step = |level: u8| [0, 95, 135, 175, 215, 255][usize::from(level % 6)];
        let cube = index - 16;
        (step(cube / 36), step(cube / 6), step(cube))
    }

    #[test]
    fn every_tone_of_the_light_table_that_is_words_reads_on_white() {
        for tone in TONES {
            // The terminal's own foreground, a tab with its own ground, the
            // text of a diff's fill, chrome, and the calendar's cells.
            if matches!(
                tone,
                Tone::Plain
                    | Tone::Strong
                    | Tone::Slant
                    | Tone::TabOpen
                    | Tone::TabDanger
                    | Tone::TabWait
                    | Tone::TabYes
                    | Tone::TabNo
                    | Tone::ModeOpen
                    | Tone::SynText
                    | Tone::Faint
                    | Tone::Heat1
                    | Tone::Heat2
                    | Tone::Heat3
            ) {
                continue;
            }
            let shade = paper_rgb(tone).unwrap_or_default();
            assert!(on_white(shade) >= 4.5, "{tone:?}: {}", on_white(shade));
            let step = paper_step(tone).unwrap_or_else(|| nearest(shade));
            let drawn = on_white(stepped(step));
            assert!(drawn >= 4.5, "{tone:?} in 256 colours: {drawn}");
        }
    }

    #[test]
    fn the_light_table_paints_native_paper_tones_fills_and_tabs() {
        for depth in [Depth::True, Depth::Ansi256, Depth::Ansi16] {
            let dark = Theme::new(depth, false);
            let light = Theme::new(depth, false).on_paper(true);
            assert_ne!(light.tone(Tone::Warn), dark.tone(Tone::Warn), "{depth:?}");
            assert_ne!(
                light.run(Tone::Warn, Fill::Band),
                dark.run(Tone::Warn, Fill::Band),
                "{depth:?}"
            );
            assert_eq!(light.tone(Tone::Plain), dark.tone(Tone::Plain));
            if depth != Depth::Ansi16 {
                assert_ne!(light.fill(Fill::Band), dark.fill(Fill::Band), "{depth:?}");
                assert_ne!(light.fill(Fill::Added), dark.fill(Fill::Added), "{depth:?}");
                assert_ne!(
                    light.tone(Tone::TabOpen),
                    dark.tone(Tone::TabOpen),
                    "{depth:?}"
                );
                assert_ne!(
                    light.tone(Tone::TabDanger),
                    dark.tone(Tone::TabDanger),
                    "{depth:?}"
                );
            }
        }
        let sixteen = Theme::new(Depth::Ansi16, false).on_paper(true);
        assert_eq!(sixteen.tone(Tone::Warn), "\x1b[22;33m");
        assert_eq!(sixteen.tone(Tone::TabDanger), "\x1b[1;97;41m");
        // Sixteen colours have no fill for a diff: its rows stand on white.
        assert_eq!(sixteen.run(Tone::Warn, Fill::Added).0, "\x1b[22;33m");
        // Code is coloured from the light table, whatever `COLORFGBG` says.
        let said = Theme {
            light: true,
            ..Theme::new(Depth::True, false).on_paper(true)
        };
        assert_eq!(
            said.run(Tone::SynKeyword, Fill::None).0,
            "\x1b[22;38;2;184;34;74m"
        );
    }

    #[test]
    fn no_colour_writes_no_escape() {
        let light = Theme::new(Depth::None, false).on_paper(true);
        assert!(TONES.iter().all(|tone| light.tone(*tone).is_empty()));
        let theme = Theme::new(Depth::None, false);
        assert_eq!(theme.tone(Tone::Accent), "");
        assert_eq!(theme.fill(Fill::Band), ("", ""));
    }

    #[test]
    fn plain_text_keeps_the_terminal_foreground() {
        let theme = Theme::new(Depth::True, false);
        assert_eq!(theme.tone(Tone::Plain), "\x1b[22;39m");
        assert_eq!(theme.tone(Tone::Accent), "\x1b[22;38;2;240;93;59m");
        assert_eq!(theme.tone(Tone::Strong), "\x1b[1;39m");
    }

    #[test]
    fn the_tones_of_the_models_text() {
        let paint = |depth, tone| Theme::new(depth, false).tone(tone).to_owned();
        assert_eq!(paint(Depth::True, Tone::Code), "\x1b[22;38;2;102;197;219m");
        assert_eq!(paint(Depth::Ansi256, Tone::Code), "\x1b[22;38;5;80m");
        assert_eq!(paint(Depth::Ansi16, Tone::Code), "\x1b[22;36m");
        assert_eq!(
            paint(Depth::True, Tone::Subhead),
            "\x1b[1;38;2;133;139;152m"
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
