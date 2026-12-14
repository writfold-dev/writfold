//! Editing one JSON value of a record's file in place (#278): the value
//! of one top-level key is replaced and a member is added or replaced
//! beside it, and every other byte of the file stays as it was (key
//! order, indentation, line ends included). Tested IO; the decision to
//! change a state is the kernel's.
use super::json::quote;

/// One top-level member of an object: where its key and value are.
struct Member {
    key: String,
    key_start: usize,
    value: (usize, usize),
}

fn skip_space(b: &[u8], mut i: usize) -> usize {
    while b.get(i).is_some_and(u8::is_ascii_whitespace) {
        i += 1;
    }
    i
}

/// The end of the string literal that starts at `i`.
fn string_end(b: &[u8], i: usize) -> Option<usize> {
    let mut at = i + 1;
    while let Some(&c) = b.get(at) {
        match c {
            b'"' => return Some(at + 1),
            b'\\' => at += 2,
            _ => at += 1,
        }
    }
    None
}

/// The end of the value that starts at `i`.
fn value_end(b: &[u8], i: usize) -> Option<usize> {
    match b.get(i)? {
        b'"' => string_end(b, i),
        b'{' | b'[' => {
            let mut depth = 0usize;
            let mut at = i;
            while let Some(&c) = b.get(at) {
                match c {
                    b'"' => at = string_end(b, at)?,
                    b'{' | b'[' => {
                        depth += 1;
                        at += 1;
                    }
                    b'}' | b']' => {
                        depth = depth.checked_sub(1)?;
                        at += 1;
                        if depth == 0 {
                            return Some(at);
                        }
                    }
                    _ => at += 1,
                }
            }
            None
        }
        _ => {
            let len = b[i..]
                .iter()
                .position(|c| matches!(c, b',' | b'}' | b']') || c.is_ascii_whitespace())?;
            (len > 0).then_some(i + len)
        }
    }
}

/// The members of the top-level object, or `None` when the text is not
/// one (as far as this scanner reads it).
fn members(text: &str) -> Option<Vec<Member>> {
    let b = text.as_bytes();
    let mut i = skip_space(b, 0);
    if b.get(i) != Some(&b'{') {
        return None;
    }
    i = skip_space(b, i + 1);
    let mut out = Vec::new();
    while b.get(i) != Some(&b'}') {
        if b.get(i) != Some(&b'"') {
            return None;
        }
        let end = string_end(b, i)?;
        let key = serde_json::from_str::<String>(text.get(i..end)?).ok()?;
        let colon = skip_space(b, end);
        if b.get(colon) != Some(&b':') {
            return None;
        }
        let start = skip_space(b, colon + 1);
        let stop = value_end(b, start)?;
        out.push(Member {
            key,
            key_start: i,
            value: (start, stop),
        });
        i = skip_space(b, stop);
        match b.get(i) {
            Some(b',') => i = skip_space(b, i + 1),
            Some(b'}') => {}
            _ => return None,
        }
    }
    Some(out)
}

/// The one-based line of a unique top-level key in validated JSON.
pub(crate) fn key_line(text: &str, key: &str) -> Option<u32> {
    let found = members(text)?;
    let mut hits = found.iter().filter(|member| member.key == key);
    let prefix = text.get(..hits.next()?.key_start)?;
    if hits.next().is_some() {
        return None;
    }
    let breaks = prefix.bytes().filter(|&byte| byte == b'\n').count();
    u32::try_from(breaks).ok()?.checked_add(1)
}

/// The string value of a top-level key, when the key occurs once and
/// holds a string.
pub fn string_of(text: &str, key: &str) -> Option<String> {
    let found = members(text)?;
    let mut hits = found.iter().filter(|m| m.key == key);
    let one = hits.next()?;
    if hits.next().is_some() {
        return None;
    }
    serde_json::from_str::<String>(text.get(one.value.0..one.value.1)?).ok()
}

/// The value of one field of the member added beside the word: a line of
/// text, or a list of lines (the receipts a gated change stood on).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Val {
    Text(String),
    List(Vec<String>),
}

impl From<String> for Val {
    fn from(text: String) -> Self {
        Val::Text(text)
    }
}

impl From<&str> for Val {
    fn from(text: &str) -> Self {
        Val::Text(text.to_owned())
    }
}

impl Val {
    fn render(&self) -> String {
        match self {
            Val::Text(text) => quote(text),
            Val::List(items) => format!(
                "[{}]",
                items
                    .iter()
                    .map(|i| quote(i))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }
}

/// What an edit of one member is made of.
pub struct Change<'a> {
    /// The key whose string value becomes `word`.
    pub key: &'a str,
    pub word: &'a str,
    /// A member `(key, object fields)` added after it, or replaced.
    pub beside: Option<(&'a str, &'a [(&'a str, Val)])>,
}

/// The whitespace before the first non-space of the line `at` is on, when
/// nothing else is before `at` on it.
fn indent_of(text: &str, at: usize) -> Option<&str> {
    let line = text.get(..at)?.rsplit('\n').next()?;
    line.bytes()
        .all(|c| c == b' ' || c == b'\t')
        .then_some(line)
}

/// A rendered object: one field a line in the file's own layout, or on
/// one line when the file keeps its members on one.
fn object(fields: &[(&str, Val)], indent: Option<&str>, eol: &str) -> String {
    let one = |(k, v): &(&str, Val)| format!("{}: {}", quote(k), v.render());
    match indent {
        None => format!(
            "{{{}}}",
            fields.iter().map(one).collect::<Vec<_>>().join(", ")
        ),
        Some(base) => {
            let unit = if base.contains('\t') { "\t" } else { "  " };
            let lines: Vec<String> = fields
                .iter()
                .map(|f| format!("{base}{unit}{}", one(f)))
                .collect();
            format!("{{{eol}{}{eol}{base}}}", lines.join(&format!(",{eol}")))
        }
    }
}

/// The text with `change` made, or `None` when the key is missing, holds
/// no string, or occurs twice (or the text is not an object).
pub fn apply(text: &str, change: &Change<'_>) -> Option<String> {
    let found = members(text)?;
    let mut hits = found.iter().filter(|m| m.key == change.key);
    let state = hits.next()?;
    if hits.next().is_some() || !text.get(state.value.0..)?.starts_with('"') {
        return None;
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut edits: Vec<(usize, usize, String)> =
        vec![(state.value.0, state.value.1, quote(change.word))];
    if let Some((name, fields)) = change.beside {
        let mut own = found.iter().filter(|m| m.key == name);
        let existing = own.next();
        if own.next().is_some() {
            return None;
        }
        match existing {
            Some(m) => {
                let indent = indent_of(text, m.key_start);
                edits.push((m.value.0, m.value.1, object(fields, indent, eol)));
            }
            None => {
                let indent = indent_of(text, state.key_start);
                let body = object(fields, indent, eol);
                let at = state.value.1;
                let member = match indent {
                    Some(base) => format!(",{eol}{base}{}: {body}", quote(name)),
                    None => format!(", {}: {body}", quote(name)),
                };
                edits.push((at, at, member));
            }
        }
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.0));
    let mut out = text.to_owned();
    for (from, to, with) in edits {
        out.replace_range(from..to, &with);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::{Change, Val, apply, members, string_of};

    const FILE: &str = "{\n  \"id\": \"a\",\n  \"lifecycle\": \"active\",\n  \"notes\": \"has \\\"lifecycle\\\": {\\\"x\\\": 1}\",\n  \"n\": [1, {\"lifecycle\": \"x\"}],\n  \"schema_version\": 1\n}\n";

    fn change<'a>(word: &'a str, beside: Option<(&'a str, &'a [(&'a str, Val)])>) -> Change<'a> {
        Change {
            key: "lifecycle",
            word,
            beside,
        }
    }

    fn fields() -> Vec<(&'static str, Val)> {
        vec![("from", "active".into()), ("to", "retired".into())]
    }

    #[test]
    fn only_the_top_level_key_is_read() {
        assert_eq!(string_of(FILE, "lifecycle").as_deref(), Some("active"));
        assert_eq!(string_of(FILE, "schema_version"), None);
        assert_eq!(members("[1]").map(|m| m.len()), None);
        assert_eq!(members("{\"a\": }").map(|m| m.len()), None);
    }

    #[test]
    fn one_value_is_replaced_and_every_other_byte_kept() {
        let out = apply(FILE, &change("retired", None)).unwrap_or_default();
        assert_eq!(out, FILE.replacen("\"active\"", "\"retired\"", 1));
        // CRLF, tabs and key order are kept.
        let crlf = FILE.replace('\n', "\r\n").replace("  ", "\t");
        let out = apply(&crlf, &change("retired", None)).unwrap_or_default();
        assert_eq!(out, crlf.replacen("\"active\"", "\"retired\"", 1));
    }

    #[test]
    fn a_member_is_added_beside_the_word_in_the_files_layout() {
        let f = fields();
        let out =
            apply(FILE, &change("retired", Some(("writfold_change", &f)))).unwrap_or_default();
        let want = FILE.replacen(
            "\"lifecycle\": \"active\"",
            "\"lifecycle\": \"retired\",\n  \"writfold_change\": {\n    \"from\": \"active\",\n    \"to\": \"retired\"\n  }",
            1,
        );
        assert_eq!(out, want);
        assert!(serde_json::from_str::<serde_json::Value>(&out).is_ok());
        // The key is replaced in place when it is already there.
        let again =
            apply(&out, &change("active", Some(("writfold_change", &f)))).unwrap_or_default();
        assert_eq!(
            again,
            out.replacen("\"lifecycle\": \"retired\"", "\"lifecycle\": \"active\"", 1)
        );
        let crlf = FILE.replace('\n', "\r\n");
        let out =
            apply(&crlf, &change("retired", Some(("writfold_change", &f)))).unwrap_or_default();
        assert!(
            out.contains("\"retired\",\r\n  \"writfold_change\": {\r\n    \"from\""),
            "{out:?}"
        );
        assert!(!out.replace("\r\n", "").contains('\n'));
    }

    #[test]
    fn a_one_line_file_gets_a_one_line_member() {
        let text = "{\"id\": \"a\", \"lifecycle\": \"active\"}\n";
        let f = fields();
        let out =
            apply(text, &change("retired", Some(("writfold_change", &f)))).unwrap_or_default();
        assert_eq!(
            out,
            "{\"id\": \"a\", \"lifecycle\": \"retired\", \"writfold_change\": {\"from\": \"active\", \"to\": \"retired\"}}\n"
        );
    }

    #[test]
    fn a_key_that_is_missing_twice_or_not_a_string_is_not_edited() {
        assert!(apply("{\"id\": \"a\"}\n", &change("x", None)).is_none());
        assert!(
            apply(
                "{\"lifecycle\": \"a\", \"lifecycle\": \"b\"}",
                &change("x", None)
            )
            .is_none()
        );
        assert!(apply("{\"lifecycle\": 3}", &change("x", None)).is_none());
        assert!(apply("[\"lifecycle\"]", &change("x", None)).is_none());
    }

    #[test]
    fn a_list_field_is_one_json_array() {
        let f = vec![
            ("to", Val::from("retired")),
            ("receipts", Val::List(vec!["runs/r/gates/g-1.json".into()])),
        ];
        let out =
            apply(FILE, &change("retired", Some(("writfold_change", &f)))).unwrap_or_default();
        assert!(
            out.contains("\"receipts\": [\"runs/r/gates/g-1.json\"]"),
            "{out}"
        );
        assert!(serde_json::from_str::<serde_json::Value>(&out).is_ok());
    }
}
