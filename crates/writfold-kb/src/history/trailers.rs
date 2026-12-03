//! Which lines of a commit message are counted trailers, and the tracker
//! references they name (#31). Tested, not proved.
//!
//! The subject line never counts. A later paragraph is a trailer block
//! when each of its lines is a trailer: `Key: value`, or `Key value` for a
//! counted key whose value is all references (`Refs #31`), so prose that
//! starts with "Closes" is not one. In a block, a line with a counted key
//! is a counted trailer: each part of its value (split at commas and
//! spaces) that is a reference is named; a counted trailer that names none
//! is unread. A key that is not counted adds nothing.
use super::links::Links;

/// One reference a commit names, with the key it was named under.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Named {
    pub key: String,
    pub reference: String,
}

/// What one message says: the references, and how many counted trailers
/// named nothing readable.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Said {
    pub named: Vec<Named>,
    pub unread: usize,
}

/// A reference as written, in the form it is compared in: a GitHub issue
/// or pull URL is `owner/repo#N`; a ticket-shaped word is upper-cased.
pub fn normal(part: &str) -> String {
    let part =
        part.trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']' | '.' | ';' | '<' | '>'));
    if let Some(rest) = part.strip_prefix("https://github.com/") {
        let bits: Vec<&str> = rest.trim_end_matches('/').split('/').collect();
        if let [owner, repo, "issues" | "pull", n] = bits.as_slice()
            && !n.is_empty()
            && n.bytes().all(|b| b.is_ascii_digit())
        {
            return format!("{owner}/{repo}#{n}");
        }
    }
    let ticket = part.split_once('-').is_some_and(|(word, n)| {
        word.bytes().next().is_some_and(|b| b.is_ascii_alphabetic())
            && word.bytes().all(|b| b.is_ascii_alphanumeric())
            && !n.is_empty()
            && n.bytes().all(|b| b.is_ascii_digit())
    });
    match ticket {
        true => part.to_ascii_uppercase(),
        false => part.to_owned(),
    }
}

/// The references in a trailer's value, and whether any part was one.
fn references(links: &Links, value: &str) -> (Vec<String>, bool) {
    let parts: Vec<&str> = value
        .split([',', ' ', '\t'])
        .filter(|p| !p.is_empty())
        .collect();
    let found: Vec<String> = parts
        .iter()
        .map(|p| normal(p))
        .filter(|p| links.is_reference(p))
        .collect();
    let all = !parts.is_empty() && found.len() == parts.len();
    (found, all)
}

/// A trailer line's key and value: `Key: value`, or `Key value` for a
/// counted key whose value is all references.
fn trailer<'a>(links: &Links, line: &'a str) -> Option<(&'a str, &'a str)> {
    let token =
        |k: &str| !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if let Some((key, value)) = line.split_once(':')
        && token(key)
    {
        return Some((key, value.trim()));
    }
    let (key, value) = line.split_once([' ', '\t'])?;
    (links.counts(key) && references(links, value).1).then_some((key, value.trim()))
}

/// The counted trailers of `message`.
pub fn read(links: &Links, message: &str) -> Said {
    let mut said = Said::default();
    let body = message.split_once('\n').map_or("", |(_, rest)| rest);
    for paragraph in body.split("\n\n") {
        let lines: Vec<&str> = paragraph
            .lines()
            .map(str::trim_end)
            .filter(|l| !l.trim().is_empty())
            .collect();
        let parsed: Option<Vec<(&str, &str)>> = lines.iter().map(|l| trailer(links, l)).collect();
        let Some(parsed) = parsed.filter(|p| !p.is_empty()) else {
            continue;
        };
        for (key, value) in parsed.into_iter().filter(|(k, _)| links.counts(k)) {
            let (found, _) = references(links, value);
            if found.is_empty() {
                said.unread += 1;
            }
            said.named.extend(found.into_iter().map(|reference| Named {
                key: key.to_owned(),
                reference,
            }));
        }
    }
    said
}

#[cfg(test)]
mod tests;
