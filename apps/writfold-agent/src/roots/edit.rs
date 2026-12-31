//! In-place line editing of the operator's own `harness.toml` (#1010, #1339,
//! #1354, #1314, #1677): adding/removing statement scopes (`model:<id>`,
//! `web:<origin>`, `read:<path>`, `work:<path>` under `[[hold]]` with
//! `in = "..."`) and `[mode] open_in_cycle = true`.
//! Every other line and comment stays intact, and every edit parses its input
//! and reads back its output through the one `writfold_sources::defs` reader
//! (`super::parse`).
use std::ops::Range;
use writfold_harness::standings::{ScopeKind, StatementTable};

fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.split_inclusive('\n').scan(0_usize, |at, line| {
        let start = *at;
        *at = at.saturating_add(line.len());
        Some((start, line))
    })
}

fn newline(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

fn spliced(text: &str, at: Range<usize>, with: &str) -> String {
    let mut out = text.to_owned();
    out.replace_range(at, with);
    out
}

fn valid_word(word: &str) -> Result<(), String> {
    if word.is_empty() || word.contains(|c: char| c.is_control() || "\"\\".contains(c)) {
        return Err(format!("{word:?} cannot be written in the file"));
    }
    Ok(())
}

/// Convert a plain `[hold]` header into `[[hold]]` so a file with `[[hold]]`
/// entries remains valid TOML 1.0 (TOML forbids mixing `[hold]` and `[[hold]]`).
fn promote_hold_to_rows(text: &str) -> String {
    let mut out = text.to_owned();
    let mut offset = 0_usize;
    let ranges: Vec<Range<usize>> = lines(text)
        .filter_map(|(at, line)| {
            let trimmed = line.trim();
            let head = trimmed.split('#').next().unwrap_or("").trim();
            if head == "[hold]" {
                let pos = line.find("[hold]")?;
                Some(at.saturating_add(pos)..at.saturating_add(pos + 6))
            } else {
                None
            }
        })
        .collect();
    for range in ranges {
        let s = range.start.saturating_add(offset);
        let e = range.end.saturating_add(offset);
        out.replace_range(s..e, "[[hold]]");
        offset = offset.saturating_add(2);
    }
    out
}

/// Locate a `[hold]` or `[[hold]]` block whose `in` equals `want_in` (`None`
/// for a general block with no `in`). Returns `(header_end, scopes_open_bracket)`.
fn find_hold_block(text: &str, want_in: Option<&str>) -> Option<(usize, Option<usize>)> {
    let mut blocks: Vec<(usize, Option<String>, Option<usize>)> = Vec::new();
    let mut in_hold = false;
    for (at, line) in lines(text) {
        let bare = line.split('#').next().unwrap_or("").trim();
        if bare.starts_with('[') && bare.ends_with(']') && !bare.contains('=') {
            in_hold = bare == "[hold]" || bare == "[[hold]]";
            if in_hold {
                blocks.push((at.saturating_add(line.len()), None, None));
            }
            continue;
        }
        if !in_hold {
            continue;
        }
        let Some(block) = blocks.last_mut() else {
            continue;
        };
        let Some((key, val)) = bare.split_once('=') else {
            continue;
        };
        match key.trim() {
            "in" => {
                let v = val.trim();
                let unq = v
                    .strip_prefix('"')
                    .and_then(|r| r.strip_suffix('"'))
                    .or_else(|| v.strip_prefix('\'').and_then(|r| r.strip_suffix('\'')));
                if let Some(s) = unq {
                    block.1 = Some(s.to_owned());
                }
            }
            "scopes" => {
                if let Some(pos) = line.find('[') {
                    block.2 = Some(at.saturating_add(pos));
                }
            }
            _ => {}
        }
    }
    blocks
        .into_iter()
        .find(|(_, got_in, _)| got_in.as_deref() == want_in)
        .map(|(head, _, open)| (head, open))
}

type ScannedList = (usize, Vec<(Range<usize>, String)>);

/// Find the byte range of the closing `]` and each quoted string item inside
/// the `[...]` list starting at `open`.
fn scan_string_list(text: &str, open: usize) -> Option<ScannedList> {
    let mut items = Vec::new();
    let mut in_str: Option<(char, usize, String)> = None;
    let mut comment = false;
    let mut escape = false;
    for (rel, ch) in text.get(open.saturating_add(1)..)?.char_indices() {
        let at = open.saturating_add(1).saturating_add(rel);
        if let Some((q, start, ref mut buf)) = in_str {
            if escape {
                buf.push(ch);
                escape = false;
            } else if q == '"' && ch == '\\' {
                escape = true;
            } else if ch == q {
                let val = buf.clone();
                items.push((start..at.saturating_add(1), val));
                in_str = None;
            } else {
                buf.push(ch);
            }
            continue;
        }
        match ch {
            '\n' => comment = false,
            _ if comment => {}
            '#' => comment = true,
            '"' | '\'' => in_str = Some((ch, at, String::new())),
            ']' => return Some((at, items)),
            _ => {}
        }
    }
    None
}

fn insert_scope(text: &str, want_in: Option<&str>, scope: &str) -> Result<String, String> {
    let end = newline(text);
    let working = if want_in.is_some() {
        promote_hold_to_rows(text)
    } else {
        text.to_owned()
    };
    if let Some((header_end, open)) = find_hold_block(&working, want_in) {
        if let Some(open) = open {
            let (close, _) =
                scan_string_list(&working, open).ok_or("`scopes` list is not closed")?;
            let first = open.saturating_add(1);
            let rest = working.get(first..).unwrap_or_default();
            let (line, _) = rest.split_once('\n').unwrap_or((rest, ""));
            let multiline = line.trim().is_empty() || line.trim().starts_with('#');
            if multiline {
                let after = first.saturating_add(line.len()).saturating_add(1);
                return Ok(spliced(
                    &working,
                    after..after,
                    &format!("  \"{scope}\",{end}"),
                ));
            }
            let inner = working.get(first..close).unwrap_or_default().trim();
            let comma = if inner.is_empty() { "" } else { ", " };
            return Ok(spliced(
                &working,
                first..first,
                &format!("\"{scope}\"{comma}"),
            ));
        }
        let line = format!("scopes = [\"{scope}\"]{end}");
        let mut out = working;
        if out.get(..header_end).is_some_and(|h| h.ends_with('\n')) {
            out.insert_str(header_end, &line);
        } else {
            out.insert_str(header_end, &format!("{end}{line}"));
        }
        return Ok(out);
    }
    let mut out = working;
    if !out.is_empty() && !out.ends_with('\n') {
        out.push_str(end);
    }
    match want_in {
        Some(tree) => {
            out.push_str(&format!(
                "{end}[[hold]]{end}in = \"{tree}\"{end}scopes = [\"{scope}\"]{end}"
            ));
        }
        None => {
            let has_rows = out.contains("[[hold]]");
            let hdr = if has_rows { "[[hold]]" } else { "[hold]" };
            out.push_str(&format!("{end}{hdr}{end}scopes = [\"{scope}\"]{end}"));
        }
    }
    Ok(out)
}

fn remove_item_span(text: &str, item: Range<usize>) -> String {
    let start = text
        .get(..item.start)
        .and_then(|s| s.rfind('\n'))
        .map_or(0, |at| at.saturating_add(1));
    let rest = text.get(item.end..).unwrap_or_default();
    let comma = rest
        .len()
        .saturating_sub(rest.trim_start_matches([' ', '\t']).len());
    let comma = match rest.get(comma..).and_then(|s| s.strip_prefix(',')) {
        Some(after) => comma.saturating_add(1 + usize::from(after.starts_with(' '))),
        None => 0,
    };
    let end = item.end.saturating_add(comma);
    let before = text.get(start..item.start).unwrap_or_default();
    let after = text.get(end..).unwrap_or_default();
    let (tail, _) = after.split_once('\n').unwrap_or((after, ""));
    if before.trim().is_empty() && tail.trim().is_empty() {
        let line = tail.len().saturating_add(1).min(after.len());
        return spliced(text, start..end.saturating_add(line), "");
    }
    // Clean trailing comma before `]` on single-line lists if removing the last item.
    if comma == 0 {
        let pre = text.get(..item.start).unwrap_or_default();
        let trimmed = pre.trim_end_matches([' ', '\t']);
        if let Some(before_comma) = trimmed.strip_suffix(',') {
            return spliced(text, before_comma.len()..item.end, "");
        }
    }
    spliced(text, item.start..end, "")
}

fn remove_scope(
    text: &str,
    want_in: Option<&str>,
    matches_scope: impl Fn(&str) -> bool,
) -> Result<String, String> {
    let (_, open) = find_hold_block(text, want_in).ok_or("the `[hold]` table was not found")?;
    let open = open.ok_or("`scopes` was not found")?;
    let (_, items) = scan_string_list(text, open).ok_or("`scopes` list is not closed")?;
    let Some((range, _)) = items.into_iter().find(|(_, val)| matches_scope(val)) else {
        return Err("the scope was not found in the list".to_owned());
    };
    Ok(remove_item_span(text, range))
}

/// `text` with `model:<id>` held for children, or removed (#1010, #1354).
pub fn allow(text: &str, id: &str, on: bool) -> Result<String, String> {
    let same = |one: &str| crate::providers::full(one) == crate::providers::full(id);
    let held = |text: &str| -> Result<bool, String> {
        let said = super::parse(text)?;
        Ok(said.statements.iter().any(|b| {
            b.table == StatementTable::Hold
                && b.in_tree.is_none()
                && b.scopes
                    .iter()
                    .any(|s| s.kind == ScopeKind::Model && s.target.as_deref().is_some_and(same))
        }))
    };
    if held(text)? == on {
        return Ok(text.to_owned());
    }
    valid_word(id)?;
    if id.contains(char::is_whitespace) || id.contains('#') {
        return Err(format!("{id:?} cannot be written in the file"));
    }
    let scope = format!("model:{id}");
    let out = if on {
        insert_scope(text, None, &scope)?
    } else {
        remove_scope(text, None, |val| {
            val.strip_prefix("model:").is_some_and(same)
        })?
    };
    if held(&out)? == on {
        Ok(out)
    } else {
        Err("the change did not take: edit the file by hand".to_owned())
    }
}

/// `text` with `web:<origin>` held in `[hold]` / `[[hold]]` (#1339, #1354).
pub fn keep_web(text: &str, origin: &str) -> Result<String, String> {
    let origin = origin.trim_end_matches('/');
    let held = |text: &str| -> Result<bool, String> {
        let said = super::parse(text)?;
        Ok(said.statements.iter().any(|b| {
            b.table == StatementTable::Hold
                && b.in_tree.is_none()
                && b.scopes.iter().any(|s| {
                    s.kind == ScopeKind::Web
                        && s.target
                            .as_deref()
                            .is_some_and(|t| t.trim_end_matches('/') == origin)
                })
        }))
    };
    if held(text)? {
        return Ok(text.to_owned());
    }
    valid_word(origin)?;
    if origin.contains(char::is_whitespace) || origin.contains('#') {
        return Err(format!("{origin:?} cannot be written in the file"));
    }
    let out = insert_scope(text, None, &format!("web:{origin}"))?;
    if held(&out)? {
        Ok(out)
    } else {
        Err("the change did not take: edit the file by hand".to_owned())
    }
}

/// `text` with `read:<path>` or `work:<path>` kept under `[[hold]]` with
/// `in = "<tree>"` (#1314, #1354).
pub fn keep_folder(text: &str, tree: &str, path: &str, write: bool) -> Result<String, String> {
    let kind = if write {
        ScopeKind::Work
    } else {
        ScopeKind::Read
    };
    let scope = format!("{}:{path}", kind.name());
    let held = |text: &str| -> Result<bool, String> {
        let said = super::parse(text)?;
        Ok(said.statements.iter().any(|b| {
            b.table == StatementTable::Hold
                && b.in_tree.as_ref().is_some_and(|(t, _)| t == tree)
                && b.scopes
                    .iter()
                    .any(|s| s.kind == kind && s.target.as_deref() == Some(path))
        }))
    };
    if held(text)? {
        return Ok(text.to_owned());
    }
    valid_word(tree)?;
    valid_word(path)?;
    let out = insert_scope(text, Some(tree), &scope)?;
    if held(&out)? {
        Ok(out)
    } else {
        Err("the change did not take: edit the file by hand".to_owned())
    }
}

mod send;
pub use send::keep_send;

/// Remove `read:<path>` or `work:<path>` from `[[hold]]` with `in = "<tree>"` (#1314).
pub fn forget_folder(text: &str, tree: &str, path: &str, write: bool) -> Result<String, String> {
    let kind = if write {
        ScopeKind::Work
    } else {
        ScopeKind::Read
    };
    let scope = format!("{}:{path}", kind.name());
    let held = |text: &str| -> Result<bool, String> {
        let said = super::parse(text)?;
        Ok(said.statements.iter().any(|b| {
            b.table == StatementTable::Hold
                && b.in_tree.as_ref().is_some_and(|(t, _)| t == tree)
                && b.scopes
                    .iter()
                    .any(|s| s.kind == kind && s.target.as_deref() == Some(path))
        }))
    };
    if !held(text)? {
        return Ok(text.to_owned());
    }
    let out = remove_scope(text, Some(tree), |val| val == scope)?;
    if !held(&out)? {
        Ok(out)
    } else {
        Err("the change did not take: edit the file by hand".to_owned())
    }
}

/// Where `key` of `table` stands: its line's bytes, and the byte after the
/// table's header.
fn keyed(text: &str, table: &str, key: &str) -> (Option<Range<usize>>, Option<usize>) {
    let (mut inside, mut header, mut said) = (false, None, None);
    for (at, line) in lines(text) {
        let word = line.split('#').next().unwrap_or("").trim();
        if word.starts_with('[') && word.ends_with(']') && !word.contains('=') {
            inside = word == table;
            if inside {
                header = Some(at.saturating_add(line.len()));
            }
        } else if inside && (line.split_once('=')).is_some_and(|(name, _)| name.trim() == key) {
            said = Some(at..at.saturating_add(line.len()));
        }
    }
    (said, header)
}

fn put(text: &str, table: &str, header: Option<usize>, line: &str) -> String {
    let (mut out, end) = (text.to_owned(), newline(text));
    match header {
        Some(at) if out.get(..at).is_some_and(|head| head.ends_with('\n')) => {
            out.insert_str(at, &format!("{line}{end}"));
        }
        Some(at) => out.insert_str(at, &format!("{end}{line}{end}")),
        None => {
            if !out.ends_with('\n') {
                out.push_str(end);
            }
            out.push_str(&format!("{end}{table}{end}{line}{end}"));
        }
    }
    out
}

/// `text` with open kept in Shift+Tab: `[mode] open_in_cycle = true`.
pub fn keep_open(text: &str) -> Result<String, String> {
    let held = |text: &str| -> Result<bool, String> {
        Ok(super::parse(text)?
            .mode
            .open_in_cycle
            .is_some_and(|(on, _)| on))
    };
    if held(text)? {
        return Ok(text.to_owned());
    }
    const LINE: &str = "open_in_cycle = true";
    let out = match keyed(text, "[mode]", "open_in_cycle") {
        (Some(line), _) => spliced(text, line, &format!("{LINE}{}", newline(text))),
        (None, header) => put(text, "[mode]", header, LINE),
    };
    if held(&out)? {
        Ok(out)
    } else {
        Err("the change did not take: edit the file by hand".to_owned())
    }
}

#[cfg(test)]
mod tests;
