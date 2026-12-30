//! The `[mode]` tables of a harness file (#1297): the mode a session starts
//! in, the loosest it may be in, and whether open is one of Shift+Tab's
//! stops.
//!
//! ```toml
//! [mode]
//! start = "flow"          # the operator's own file only
//! most = "auto"           # a ceiling; all a project's file may say
//! open_in_cycle = true    # the operator's own file only
//!
//! [[mode.under]]          # the operator's own file only
//! path = "~/clients"
//! most = "auto"
//! ```
use writfold_core::native::approval::Mode;

/// A ceiling for the sessions below one folder.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Under {
    /// As the file wrote it: absolute or `~/…`.
    pub path: Option<String>,
    pub most: Option<Mode>,
    /// The line of its `[[mode.under]]`.
    pub line: usize,
}

/// What one file says of modes; each with its line.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ModeSaid {
    pub start: Option<(Mode, usize)>,
    pub most: Option<(Mode, usize)>,
    pub open_in_cycle: Option<(bool, usize)>,
    pub under: Vec<Under>,
}

/// The mode a file's word names.
pub fn named(word: &str) -> Option<Mode> {
    match word {
        "confirm" => Some(Mode::Confirm),
        "auto" => Some(Mode::Auto),
        "flow" => Some(Mode::Flow),
        "open" => Some(Mode::Open),
        _ => None,
    }
}

impl ModeSaid {
    /// What only the operator's own file may say, and its line.
    pub fn operators_only(&self) -> Option<(&'static str, usize)> {
        let start = self.start.map(|(_, line)| ("`[mode] start`", line));
        let kept = self
            .open_in_cycle
            .map(|(_, line)| ("`[mode] open_in_cycle`", line));
        let under = self
            .under
            .first()
            .map(|under| ("`[[mode.under]]`", under.line));
        start.or(kept).or(under)
    }
}
