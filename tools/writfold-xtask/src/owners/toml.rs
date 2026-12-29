//! Low-level TOML line/string/array helpers and shrink-only `--lower` rewriter
//! for `owners.toml` (#1695).
use super::parse::{Against, parse_against};
use std::collections::BTreeMap;

pub type TableRows = Vec<(usize, BTreeMap<String, String>)>;

pub fn strip_comment(line: &str) -> &str {
    let mut in_str = false;
    let mut escaped = false;
    for (at, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_str {
            escaped = true;
        } else if ch == '"' {
            in_str = !in_str;
        } else if ch == '#' && !in_str {
            return &line[..at];
        }
    }
    line
}

pub fn parse_str(raw: &str, line: usize) -> Result<String, String> {
    let s = raw.trim();
    if !(s.starts_with('"') && s.ends_with('"') && s.len() >= 2) {
        return Err(format!(
            "owners.toml:{line}: expected quoted string, got {s}"
        ));
    }
    let mut out = String::new();
    let mut chars = s[1..s.len() - 1].chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => return Err(format!("owners.toml:{line}: trailing backslash")),
            }
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

pub fn collect_array(
    first: &str,
    lines: &[&str],
    mut idx: usize,
    start_line: usize,
) -> Result<(String, usize), String> {
    let mut buf = first.to_owned();
    let mut depth = bracket_delta(first);
    while depth > 0 {
        if idx >= lines.len() {
            return Err(format!("owners.toml:{start_line}: unterminated array"));
        }
        let part = strip_comment(lines[idx]).trim();
        idx += 1;
        buf.push(' ');
        buf.push_str(part);
        depth += bracket_delta(part);
    }
    Ok((buf, idx))
}

fn bracket_delta(s: &str) -> isize {
    let (mut depth, mut in_str, mut esc) = (0_isize, false, false);
    for c in s.chars() {
        if esc {
            esc = false;
            continue;
        }
        if c == '\\' && in_str {
            esc = true;
        } else if c == '"' {
            in_str = !in_str;
        } else if !in_str {
            if c == '[' {
                depth += 1;
            } else if c == ']' {
                depth -= 1;
            }
        }
    }
    depth
}

pub fn parse_str_list(raw: &str, line: usize) -> Result<Vec<String>, String> {
    let s = raw.trim();
    let inner = s
        .strip_prefix('[')
        .and_then(|v| v.strip_suffix(']'))
        .ok_or_else(|| format!("owners.toml:{line}: expected array"))?
        .trim();
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    split_top_level(inner, ',')
        .into_iter()
        .filter(|part| !part.trim().is_empty())
        .map(|part| parse_str(part, line))
        .collect()
}

pub fn collect_table_array(
    first: &str,
    lines: &[&str],
    mut idx: usize,
    start_line: usize,
) -> Result<(TableRows, usize), String> {
    let mut depth = bracket_delta(first);
    let mut entries = Vec::new();
    let mut parse_line = |chunk: &str, ln: usize| -> Result<(), String> {
        for obj in extract_braces(chunk) {
            entries.push((ln, parse_inline_table(obj, ln)?));
        }
        Ok(())
    };
    parse_line(first, start_line)?;
    while depth > 0 {
        if idx >= lines.len() {
            return Err(format!("owners.toml:{start_line}: unterminated array"));
        }
        let ln = idx + 1;
        let part = strip_comment(lines[idx]).trim();
        idx += 1;
        parse_line(part, ln)?;
        depth += bracket_delta(part);
    }
    Ok((entries, idx))
}

pub fn extract_braces(s: &str) -> Vec<&str> {
    let (mut out, mut start, mut depth, mut in_str, mut esc) =
        (Vec::new(), None, 0_usize, false, false);
    for (at, c) in s.char_indices() {
        if esc {
            esc = false;
            continue;
        }
        if c == '\\' && in_str {
            esc = true;
        } else if c == '"' {
            in_str = !in_str;
        } else if !in_str {
            if c == '{' {
                if depth == 0 {
                    start = Some(at + 1);
                }
                depth += 1;
            } else if c == '}' && depth > 0 {
                depth -= 1;
                if depth == 0
                    && let Some(from) = start.take()
                {
                    out.push(&s[from..at]);
                }
            }
        }
    }
    out
}

fn split_top_level(s: &str, sep: char) -> Vec<&str> {
    let (mut out, mut start, mut b_depth, mut in_str, mut esc) =
        (Vec::new(), 0_usize, 0_usize, false, false);
    for (at, c) in s.char_indices() {
        if esc {
            esc = false;
            continue;
        }
        if c == '\\' && in_str {
            esc = true;
        } else if c == '"' {
            in_str = !in_str;
        } else if !in_str {
            if c == '[' || c == '{' {
                b_depth += 1;
            } else if (c == ']' || c == '}') && b_depth > 0 {
                b_depth -= 1;
            } else if c == sep && b_depth == 0 {
                out.push(&s[start..at]);
                start = at + c.len_utf8();
            }
        }
    }
    out.push(&s[start..]);
    out
}

pub fn parse_inline_table(body: &str, line: usize) -> Result<BTreeMap<String, String>, String> {
    let mut map = BTreeMap::new();
    for pair in split_top_level(body, ',') {
        let pair = pair.trim();
        if pair.is_empty() {
            continue;
        }
        let Some((k, v)) = pair.split_once('=') else {
            return Err(format!("owners.toml:{line}: expected key = value in table"));
        };
        map.insert(k.trim().to_owned(), v.trim().to_owned());
    }
    Ok(map)
}

/// Rewrite `against` rows in `text` to the measured counts, never raising any count.
pub fn lowered(text: &str, counts: &BTreeMap<(String, String), usize>) -> (String, usize) {
    let mut concept_name = String::new();
    let mut in_against = false;
    let mut changed = 0_usize;
    let mut out = Vec::new();
    for line in text.lines() {
        let stripped = strip_comment(line).trim();
        if stripped == "[[concept]]" {
            concept_name.clear();
            in_against = false;
        } else if let Some(rest) = stripped.strip_prefix("name")
            && let Some(val) = rest.trim().strip_prefix('=')
            && let Ok(name) = parse_str(val, 1)
        {
            concept_name = name;
        } else if stripped.starts_with("against") && stripped.contains('=') {
            in_against = true;
        }
        if in_against && let Some(row) = against_on_line(stripped) {
            let actual = counts
                .get(&(concept_name.clone(), row.module))
                .copied()
                .unwrap_or(0);
            if actual == 0 {
                changed += 1;
                if stripped.ends_with(']') {
                    in_against = false;
                }
                continue;
            }
            if actual < row.sites {
                let old = format!("sites = {}", row.sites);
                let new = format!("sites = {actual}");
                out.push(line.replacen(&old, &new, 1));
                changed += 1;
                if stripped.ends_with(']') {
                    in_against = false;
                }
                continue;
            }
        }
        if in_against && stripped.ends_with(']') {
            in_against = false;
        }
        out.push(line.to_owned());
    }
    let mut joined = out.join("\n");
    if text.ends_with('\n') {
        joined.push('\n');
    }
    (joined, changed)
}

fn against_on_line(stripped: &str) -> Option<Against> {
    if !(stripped.contains("module") && stripped.contains("sites")) {
        return None;
    }
    let body = extract_braces(stripped).into_iter().next()?;
    let map = parse_inline_table(body, 1).ok()?;
    parse_against(&map, 1).ok()
}
