//! Line-based and token-based hand-written helpers with no IO and no JSON.
use crate::model::Section;

/// The line that opens the first unmerged region of `text`: a line starting
/// `<<<<<<< `, later one that is `=======`, later one starting `>>>>>>> `
/// (#1719). All three in that order, so a heading's underline is not one.
pub fn unmerged(text: &str) -> Option<u32> {
    let mut lines = text.lines().zip(1u32..);
    let opened = lines.find(|(line, _)| line.starts_with("<<<<<<< "))?.1;
    lines.find(|(line, _)| *line == "=======")?;
    lines.find(|(line, _)| line.starts_with(">>>>>>> "))?;
    Some(opened)
}

/// Why a file with an unmerged region does not read.
pub fn unmerged_reason(line: u32) -> String {
    format!("unmerged: Git's conflict markers at line {line}")
}

/// `## ` sections outside fenced code, with one-based inclusive line spans.
pub fn sections(text: &str) -> Vec<Section> {
    let mut found: Vec<Section> = Vec::new();
    let mut fence: Option<&str> = None;
    let mut count = 0u32;
    for (index, line) in text.lines().enumerate() {
        let number = index
            .checked_add(1)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(u32::MAX);
        count = number;
        let trimmed = line.trim_start();
        let marker = ["```", "~~~"].into_iter().find(|m| trimmed.starts_with(m));
        match (fence, marker) {
            (None, Some(marker)) => fence = Some(marker),
            (Some(open), Some(marker)) if open == marker => fence = None,
            _ => {}
        }
        if fence.is_some() || marker.is_some() {
            continue;
        }
        if let Some(name) = line.strip_prefix("## ") {
            if let Some(previous) = found.last_mut() {
                previous.last = number.saturating_sub(1);
            }
            found.push(Section {
                name: name.trim().to_owned(),
                first: number,
                last: number,
            });
        }
    }
    if let Some(previous) = found.last_mut() {
        previous.last = count;
    }
    found
}

/// The one-based line of front-matter `key:`, or 1.
pub fn field_line(text: &str, key: &str) -> u32 {
    let mut lines = text.lines().enumerate();
    if lines.next().is_none_or(|(_, first)| first.trim() != "---") {
        return 1;
    }
    for (index, line) in lines {
        if line.trim() == "---" {
            break;
        }
        if line
            .split_once(':')
            .is_some_and(|(name, _)| name.trim() == key)
        {
            return index
                .checked_add(1)
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(1);
        }
    }
    1
}

/// `ABC-123` from forms such as `abc 123`, `ABC-123` or `{ABC123}`.
pub fn ticket(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let raw = raw.strip_prefix('{').unwrap_or(raw);
    let raw = raw.strip_suffix('}').unwrap_or(raw).trim();
    let letters = raw.bytes().take_while(u8::is_ascii_alphabetic).count();
    let (head, tail) = raw.split_at_checked(letters)?;
    let rest = tail.trim_start_matches([' ', '\t', '-']);
    let well_formed = letters > 0 && !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit());
    well_formed.then(|| format!("{}-{rest}", head.to_ascii_uppercase()))
}
