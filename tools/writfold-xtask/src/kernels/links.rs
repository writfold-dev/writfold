//! Parse `[[link]]` entries from `laws/laws.toml` (#1692).
use std::{fs, path::Path};

/// One `[[link]]` row of `laws/laws.toml`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Link {
    pub function: String,
    pub theorem: String,
    pub runs: bool,
    pub issue: Option<u64>,
    pub line: usize,
}

/// Read every `[[link]]` entry from `path`.
pub fn load(path: &Path) -> Result<Vec<Link>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse(&text)
}

/// Parse `[[link]]` tables from `laws.toml` text.
pub fn parse(text: &str) -> Result<Vec<Link>, String> {
    let mut out = Vec::new();
    let mut current: Option<Link> = None;
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with("[[") && line.ends_with("]]") {
            if let Some(link) = current.take() {
                finish(link, &mut out)?;
            }
            if line == "[[link]]" {
                current = Some(Link {
                    function: String::new(),
                    theorem: String::new(),
                    runs: true,
                    issue: None,
                    line: index + 1,
                });
            }
            continue;
        }
        if let Some(link) = current.as_mut() {
            apply_field(link, line)?;
        }
    }
    if let Some(link) = current.take() {
        finish(link, &mut out)?;
    }
    Ok(out)
}

fn apply_field(link: &mut Link, line: &str) -> Result<(), String> {
    let Some((key, val)) = line.split_once('=') else {
        return Ok(());
    };
    let key = key.trim();
    let val = val.trim();
    match key {
        "function" => link.function = unquote(val)?,
        "theorem" => link.theorem = unquote(val)?,
        "runs" => match val {
            "true" => link.runs = true,
            "false" => link.runs = false,
            _ => return Err(format!("line {}: invalid runs value `{val}`", link.line)),
        },
        "issue" => {
            link.issue = Some(
                val.parse::<u64>()
                    .map_err(|e| format!("line {}: invalid issue `{val}`: {e}", link.line))?,
            );
        }
        _ => {}
    }
    Ok(())
}

fn unquote(val: &str) -> Result<String, String> {
    let s = val
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .ok_or_else(|| format!("expected quoted string, got `{val}`"))?;
    Ok(s.to_owned())
}

fn finish(link: Link, out: &mut Vec<Link>) -> Result<(), String> {
    if link.function.is_empty() {
        return Err(format!("line {}: [[link]] missing function", link.line));
    }
    out.push(link);
    Ok(())
}
