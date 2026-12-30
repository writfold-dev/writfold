use crate::CodecError;
use crate::documents::{MarkdownDocument, parse_document};
use crate::slice;
use crate::unicode;
use std::collections::HashMap;
use writfold_core::diag::Span;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontmatterBlock {
    document: Option<MarkdownDocument>,
}

/// One strict front-matter diagnostic with exact byte span, 1-based line/col,
/// error code, and single-change help (#1765).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontmatterFault {
    pub code: &'static str,
    pub span: Span,
    pub line: usize,
    pub col: usize,
    pub message: String,
    pub label: String,
    pub note: Option<String>,
    pub help: String,
}

/// Result of checking a Markdown file's front matter block against the L0b
/// grammar (#1765).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedFrontmatter {
    pub present: bool,
    pub keys: Vec<String>,
    pub faults: Vec<FrontmatterFault>,
}

pub(crate) fn is_frontmatter_key(key: &str) -> bool {
    let mut bytes = key.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    (first.is_ascii_alphanumeric() || first == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

pub(crate) fn is_list_closed(raw_trimmed: &str) -> bool {
    if !raw_trimmed.starts_with('[') {
        return true;
    }
    raw_trimmed.len() >= 2 && raw_trimmed.ends_with(']')
}

fn check_line(
    line_no: usize,
    offset: usize,
    line: &str,
    keys: &mut Vec<String>,
    seen: &mut HashMap<String, usize>,
    faults: &mut Vec<FrontmatterFault>,
) {
    let trimmed = unicode::trim(line);
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return;
    }
    let Some(colon) = line.find(':') else {
        let lead = line.len().saturating_sub(unicode::trim_start(line).len());
        let start = offset.saturating_add(lead);
        faults.push(FrontmatterFault {
            code: "syntax.expected",
            span: Span::new(start, start.saturating_add(trimmed.len())),
            line: line_no,
            col: lead + 1,
            message: "front matter line has no `:`".into(),
            label: "expected `key: value`".into(),
            note: None,
            help: "write each front matter field as `key: value`".into(),
        });
        return;
    };
    let raw_key = slice::to(line, colon);
    let key = raw_key.trim_end_matches([' ', '\t']);
    if !is_frontmatter_key(key) {
        let lead = raw_key
            .len()
            .saturating_sub(unicode::trim_start(raw_key).len());
        let start = offset.saturating_add(lead);
        let width = raw_key.len().saturating_sub(lead).max(1);
        faults.push(FrontmatterFault {
            code: "syntax.expected",
            span: Span::new(start, start.saturating_add(width)),
            line: line_no,
            col: lead + 1,
            message: format!("invalid front matter key `{}`", raw_key.trim()),
            label: "invalid key".into(),
            note: None,
            help: "start the key at column 1 using letters, digits, `_`, or `-`".into(),
        });
        return;
    }
    if let Some(&first_line) = seen.get(key) {
        faults.push(FrontmatterFault {
            code: "key.twice",
            span: Span::new(offset, offset.saturating_add(key.len())),
            line: line_no,
            col: 1,
            message: format!("`{key}` is given twice"),
            label: "given again".into(),
            note: Some(format!("first given on line {first_line}")),
            help: format!("remove the duplicate `{key}` line"),
        });
    } else {
        seen.insert(key.to_owned(), line_no);
        keys.push(key.to_owned());
    }
    let after_colon = slice::from(line, colon.saturating_add(1));
    let val_lead = after_colon
        .len()
        .saturating_sub(unicode::trim_start(after_colon).len());
    let val_trimmed = unicode::trim(after_colon);
    if !is_list_closed(val_trimmed) {
        let start = offset
            .saturating_add(colon)
            .saturating_add(1)
            .saturating_add(val_lead);
        faults.push(FrontmatterFault {
            code: "syntax.expected",
            span: Span::new(start, start.saturating_add(val_trimmed.len())),
            line: line_no,
            col: colon + 1 + val_lead + 1,
            message: format!("unclosed list in `{key}`"),
            label: "list opens here".into(),
            note: None,
            help: "close the list with `]` on the same line".into(),
        });
    }
}

/// Strictly check the `---` front matter block of `text` (#1765).
pub fn check_frontmatter(text: &str) -> CheckedFrontmatter {
    let mut lines = unicode::lines(text);
    let Some((_, first)) = lines.next() else {
        return CheckedFrontmatter {
            present: false,
            keys: Vec::new(),
            faults: Vec::new(),
        };
    };
    if unicode::trim(first) != "---" {
        return CheckedFrontmatter {
            present: false,
            keys: Vec::new(),
            faults: Vec::new(),
        };
    }
    let mut keys = Vec::new();
    let mut seen: HashMap<String, usize> = HashMap::new();
    let mut faults = Vec::new();
    let mut closed = false;
    for (idx, (offset, raw_line)) in lines.enumerate() {
        let line = unicode::without_line_end(raw_line);
        if unicode::trim(line) == "---" {
            closed = true;
            break;
        }
        check_line(idx + 2, offset, line, &mut keys, &mut seen, &mut faults);
    }
    if !closed {
        faults.insert(
            0,
            FrontmatterFault {
                code: "syntax.expected",
                span: Span::new(0, 3),
                line: 1,
                col: 1,
                message: "the front matter opened here is never closed".into(),
                label: "opens here".into(),
                note: None,
                help: "add a line --- after the fields".into(),
            },
        );
    }
    CheckedFrontmatter {
        present: true,
        keys,
        faults,
    }
}

impl FrontmatterBlock {
    pub fn entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.document.iter().flat_map(MarkdownDocument::frontmatter)
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.document
            .as_ref()
            .and_then(|document| document.field(key))
    }

    pub fn get_or<'a>(&'a self, key: &str, default: &'a str) -> &'a str {
        self.get(key).unwrap_or(default)
    }
}

/// Navigation permits missing frontmatter, but never ambiguous keys.
pub fn parse_frontmatter(text: &str) -> Result<FrontmatterBlock, CodecError> {
    let mut lines = unicode::lines(text);
    let Some((_, first)) = lines.next() else {
        return Ok(FrontmatterBlock { document: None });
    };
    if unicode::trim(first) != "---" {
        return Ok(FrontmatterBlock { document: None });
    }
    let mut normalized = unicode::without_line_end(first).to_owned();
    for (_, line) in lines {
        normalized.push('\n');
        normalized.push_str(unicode::without_line_end(line));
        if unicode::trim(line) == "---" {
            return Ok(FrontmatterBlock {
                document: Some(parse_document(normalized)?),
            });
        }
    }
    Ok(FrontmatterBlock {
        document: Some(parse_document(text)?),
    })
}

/// Caller-owned ordered entries (rather than a map that discards source order).
pub fn read_frontmatter(text: &str) -> Result<Vec<(String, String)>, CodecError> {
    Ok(parse_frontmatter(text)?
        .entries()
        .map(|(key, value)| (key.into(), value.into()))
        .collect())
}

pub fn split_commas_respecting_brackets(raw: &str) -> Vec<&str> {
    let track_quotes = raw.bytes().filter(|&byte| byte == b'"').count() % 2 == 0;
    let mut quoted = false;
    let mut depth = 0usize;
    let mut start = 0;
    let mut items = Vec::new();
    for (index, character) in raw.char_indices() {
        match character {
            '"' if track_quotes => quoted = !quoted,
            '⟦' if !quoted => depth = depth.saturating_add(1),
            '⟧' if !quoted => depth = depth.saturating_sub(1),
            ',' if depth == 0 && !quoted => {
                let item = unicode::trim(slice::span(raw, start, index));
                if !item.is_empty() {
                    items.push(item);
                }
                start = index.saturating_add(1);
            }
            _ => {}
        }
    }
    let item = unicode::trim(slice::from(raw, start));
    if !item.is_empty() {
        items.push(item);
    }
    items
}

pub fn split_list_value(raw: &str) -> Vec<&str> {
    let raw = unicode::trim(raw);
    raw.strip_prefix('[')
        .and_then(|body| body.strip_suffix(']'))
        .map_or_else(Vec::new, split_commas_respecting_brackets)
}
