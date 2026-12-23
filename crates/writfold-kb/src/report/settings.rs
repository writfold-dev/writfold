//! `.writfold/reports.toml`: the KB's own say over drafting. Two keys, so it
//! is read line by line; the definition reader takes no booleans.
use crate::error::{KbError, Result};
use std::path::Path;

/// The file, relative to the KB root.
pub const SETTINGS: &str = ".writfold/reports.toml";
pub const SETTINGS_SCHEMA: &str = "writfold-reports/1";

/// Whether drafting is allowed, or why the file cannot say.
fn read(text: &str) -> std::result::Result<bool, String> {
    let (mut schema, mut draft) = (None, None);
    let lines = text
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim());
    for line in lines.filter(|l| !l.is_empty()) {
        let (key, value) = line.split_once('=').ok_or("a line is not `key = value`")?;
        let slot = match key.trim() {
            "schema" => &mut schema,
            "draft" => &mut draft,
            other => return Err(format!("unknown key `{other}`")),
        };
        if slot.replace(value.trim()).is_some() {
            return Err(format!("`{}` is given twice", key.trim()));
        }
    }
    if schema != Some(&format!("\"{SETTINGS_SCHEMA}\"")) {
        return Err(format!("schema must be \"{SETTINGS_SCHEMA}\""));
    }
    match draft {
        None | Some("true") => Ok(true),
        Some("false") => Ok(false),
        Some(_) => Err("draft must be true or false".to_owned()),
    }
}

/// Refuses when the KB takes no drafts, or its file cannot be read.
pub(super) fn drafting_allowed(root: &Path) -> Result<()> {
    let refused = |why: &str| KbError::Refused(format!("{SETTINGS}: {why}; nothing was drafted"));
    let text = match std::fs::read_to_string(root.join(SETTINGS)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(refused(&e.to_string())),
    };
    match read(&text).map_err(|why| refused(&why))? {
        true => Ok(()),
        false => Err(refused("draft = false, this KB takes no report drafts")),
    }
}
