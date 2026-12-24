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

fn quoted(value: &str) -> Option<&str> {
    value.strip_prefix('"')?.strip_suffix('"')
}

fn mode(value: &str) -> Result<Mode, String> {
    quoted(value)
        .and_then(named)
        .ok_or_else(|| "a mode is \"confirm\", \"auto\", \"flow\" or \"open\"".to_owned())
}

impl ModeSaid {
    /// One line of `table`, `[mode]` or `[[mode.under]]`.
    pub fn said(
        &mut self,
        table: &str,
        (key, value): (&str, &str),
        line: usize,
    ) -> Result<(), String> {
        match table {
            "mode" => self.line(key, value, line),
            _ => self.under_line(key, value),
        }
    }

    fn line(&mut self, key: &str, value: &str, line: usize) -> Result<(), String> {
        match key {
            "start" => self.start = Some((mode(value)?, line)),
            "most" => self.most = Some((mode(value)?, line)),
            "open_in_cycle" => {
                let on = match value {
                    "true" => true,
                    "false" => false,
                    _ => return Err("`open_in_cycle` is true or false".into()),
                };
                self.open_in_cycle = Some((on, line));
            }
            _ => return Err(format!("`{key}` is not a key of `[mode]`")),
        }
        Ok(())
    }

    /// A `[[mode.under]]` line: a new ceiling begins, and its table.
    pub fn another(&mut self, line: usize) -> &'static str {
        self.under.push(Under {
            line,
            ..Under::default()
        });
        "mode.under"
    }

    /// One line of the last `[[mode.under]]`.
    fn under_line(&mut self, key: &str, value: &str) -> Result<(), String> {
        let Some(last) = self.under.last_mut() else {
            return Err("no `[[mode.under]]` above".into());
        };
        match key {
            "path" => {
                let path = quoted(value).filter(|path| !path.is_empty());
                last.path = Some(path.ok_or("`path` is a quoted folder")?.to_owned());
            }
            "most" => last.most = Some(mode(value)?),
            _ => return Err(format!("`{key}` is not a key of `[[mode.under]]`")),
        }
        Ok(())
    }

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
