//! `[screen]` of the operator's harness file: how the terminal is used
//! (#873, #874). The environment counts over it.

use writfold_harness_view::presence::Bell;

/// How the session uses the terminal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Screen {
    /// The whole screen, or the inline surface in the shell's scrollback.
    pub full: bool,
    /// The wheel, clicks and selecting. Off, the terminal keeps the mouse.
    pub mouse: bool,
    /// A tip under the line of a running turn.
    pub tips: bool,
    /// The glyph of a running turn moves.
    pub motion: bool,
    /// The model's markdown is laid out; off, it is shown as written (#910).
    pub markdown: bool,
    /// The light table of tones, for a terminal with a white ground (#1433).
    pub light: bool,
    /// When the terminal is rung (#1589).
    pub bell: Bell,
    /// Rows that only changed place are moved by the terminal (#1807); off,
    /// every row that changed is written again.
    pub moves: bool,
    /// Whether `/status` shows the signed-in account address (#921); off,
    /// it shows `signed in` only.
    pub account: bool,
}

impl Default for Screen {
    fn default() -> Self {
        Screen {
            full: true,
            mouse: true,
            tips: true,
            motion: true,
            markdown: true,
            light: false,
            bell: Bell::All,
            moves: true,
            account: true,
        }
    }
}

impl Screen {
    #[cfg(test)]
    pub(super) fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        if key == "mode" {
            self.full = match value {
                "\"full\"" => true,
                "\"inline\"" => false,
                _ => return Err("`mode` is \"full\" or \"inline\"".to_owned()),
            };
            return Ok(());
        }
        if key == "theme" {
            self.light = match value {
                "\"light\"" => true,
                "\"dark\"" => false,
                _ => return Err("`theme` is \"dark\" or \"light\"".to_owned()),
            };
            return Ok(());
        }
        if key == "bell" {
            self.bell = match value {
                "true" => Bell::All,
                "\"asking\"" => Bell::Asking,
                "false" => Bell::Off,
                _ => return Err("`bell` is true, false or \"asking\"".to_owned()),
            };
            return Ok(());
        }
        let on = match key {
            "mouse" => &mut self.mouse,
            "tips" => &mut self.tips,
            "motion" => &mut self.motion,
            "markdown" => &mut self.markdown,
            "moves" => &mut self.moves,
            "account" => &mut self.account,
            _ => return Err(format!("`{key}` is not a key of `[screen]`")),
        };
        *on = value
            .parse()
            .map_err(|why| format!("`{key}` is true or false: {why}"))?;
        Ok(())
    }

    /// The same, with what the environment says: `WRITFOLD_SCREEN` is
    /// `full` or `inline`, `WRITFOLD_THEME` is `dark` or `light`,
    /// `WRITFOLD_MOUSE=0` leaves the mouse to the terminal,
    /// `WRITFOLD_BELL=0` rings none and `WRITFOLD_MOVES=0` moves no row.
    pub fn with(mut self, var: impl Fn(&str) -> Option<String>) -> Self {
        match var("WRITFOLD_SCREEN").as_deref() {
            Some("full") => self.full = true,
            Some("inline") => self.full = false,
            _ => {}
        }
        match var("WRITFOLD_THEME").as_deref() {
            Some("light") => self.light = true,
            Some("dark") => self.light = false,
            _ => {}
        }
        if var("WRITFOLD_MOUSE").as_deref() == Some("0") {
            self.mouse = false;
        }
        if var("WRITFOLD_BELL").as_deref() == Some("0") {
            self.bell = Bell::Off;
        }
        if var("WRITFOLD_MOVES").as_deref() == Some("0") {
            self.moves = false;
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_sets_each_key_and_the_environment_counts_over_it() -> Result<(), String> {
        let text = "[screen]\nmode = \"inline\"\nmouse = false\ntips = false\nmotion = false\nmarkdown = false\ntheme = \"light\"\nbell = false\nmoves = false\naccount = false\n";
        let set = crate::roots::parse(&format!("schema = \"writfold-harness/1\"\n{text}"))?;
        let (screen, line) = set.screen.ok_or("no [screen]")?;
        let none = Screen {
            full: false,
            mouse: false,
            tips: false,
            motion: false,
            markdown: false,
            light: true,
            bell: Bell::Off,
            moves: false,
            account: false,
        };
        assert_eq!((screen, line), (none, 3));
        assert_eq!(set.operators_only(), Some(("`[screen]`", 3)));
        let full = screen.with(|name| (name == "WRITFOLD_SCREEN").then(|| "full".to_owned()));
        assert!(full.full && !full.mouse);
        let dark = screen.with(|name| (name == "WRITFOLD_THEME").then(|| "dark".to_owned()));
        assert!(!dark.light);
        let mut one = Screen::default();
        assert!(one.set("mode", "\"wide\"").is_err());
        assert!(one.set("colour", "true").is_err());
        assert!(one.set("tips", "yes").is_err());
        assert!(one.set("theme", "\"auto\"").is_err());
        assert!(one.set("bell", "\"always\"").is_err());
        one.set("bell", "\"asking\"")?;
        assert_eq!(one.bell, Bell::Asking);
        Ok(())
    }
}
