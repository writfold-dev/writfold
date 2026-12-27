//! The words of the vocabulary language ([`super::print`]): a name, bare
//! or in backticks, a text in quotes, and the note for what the language
//! cannot say yet. Tested IO.

/// The words of a formula and the two values: never a bare name.
pub const RESERVED: [&str; 14] = [
    "all", "some", "no", "lone", "one", "disj", "and", "or", "not", "implies", "iff", "in", "true",
    "false",
];
/// The type words: no kind's name.
pub const TYPES: [&str; 6] = ["text", "int", "bool", "null", "any", "ref"];
/// The other words: of a declaration, and inside a block.
pub const DECLARATION: [&str; 7] = [
    "abstract",
    "kind",
    "extend",
    "is",
    "relation",
    "lifecycle",
    "rule",
];
pub const INSIDE: [&str; 22] = [
    "via", "list", "of", "acyclic", "source", "target", "per", "at", "most", "state", "final",
    "never", "through", "reach", "from", "after", "the", "fact", "needs", "gate", "one", "some",
];

/// Whether `word` is letters, digits and `_` with single hyphens inside,
/// not starting with a digit.
fn word(word: &str) -> bool {
    let mut parts = word.split('-');
    let body = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    let first = parts.next().unwrap_or_default();
    body(first) && !first.starts_with(|c: char| c.is_ascii_digit()) && parts.all(body)
}

/// Whether the bare form can write `name`.
pub fn bare(name: &str) -> bool {
    name.split('/').all(word) && !RESERVED.contains(&name)
}

/// Whether the language can write `name` at all, bare or in backticks.
pub fn sayable(name: &str) -> bool {
    let quoted = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'/' | b'-');
    !name.is_empty() && name.bytes().all(quoted)
}

/// `name`, in backticks when the bare form cannot write it.
pub fn name(name: &str) -> String {
    match bare(name) {
        true => name.to_owned(),
        false => format!("`{name}`"),
    }
}

/// Names that are a set: sorted, each written, joined with `sep`.
pub fn set<'a>(names: impl IntoIterator<Item = &'a str>, sep: &str) -> String {
    let mut all: Vec<&str> = names.into_iter().collect();
    all.sort_unstable();
    all.dedup();
    let all: Vec<String> = all.into_iter().map(name).collect();
    all.join(sep)
}

/// A character a page never holds as it is: a control character, or one
/// of the two Unicode line separators.
fn refused(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')
}

/// `text` for a comment: one line, every control character a space.
pub fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if refused(c) { ' ' } else { c })
        .collect()
}

/// A text in quotes, with `\\`, `\"`, `\n`, `\t` and `\u{…}` for any other
/// control character: it says `value` exactly.
pub fn text(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if refused(c) => out.extend(c.escape_unicode()),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The comment line for what the language cannot say yet.
pub fn missing(what: &str) -> String {
    format!("-- not in the language yet: {}", clean(what))
}
