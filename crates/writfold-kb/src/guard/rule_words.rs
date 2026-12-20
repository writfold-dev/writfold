//! A `commands` rule's word keys (#397, RFC
//! 2026-12-04-rule-scope-words-and-patterns): `command_has` and
//! `command_lacks`, the words the matched command must hold, or must not
//! hold, for the rule to judge it. Whether it does is
//! [`writfold_core::rulescope::in_word_scope`] (proved): a word that holds
//! an expansion was not read, and a word that did not read keeps the rule.
//!
//! Which words a command has (after the rule's first words, a redirection
//! written apart from its target joined to it) and the keys' checks are
//! tested here.
use super::rule_lists::strings;
use super::rules::Rule;
use crate::defs::{Check, Spanned, Text};
use crate::shell::Invocation;
use writfold_core::rulescope::in_word_scope;

/// The two word keys of a rule; empty when absent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Words {
    pub has: Vec<String>,
    pub lacks: Vec<String>,
}

impl Words {
    pub fn is_empty(&self) -> bool {
        self.has.is_empty() && self.lacks.is_empty()
    }

    /// The keys as `kb policy` shows them on a rule's row.
    pub fn shown(&self) -> String {
        let mut out = String::new();
        for (key, words) in [("command_has", &self.has), ("command_lacks", &self.lacks)] {
            if !words.is_empty() {
                out.push_str(&format!(" {key}={}", words.join(",")));
            }
        }
        out
    }
}

/// Parse `command_has` and `command_lacks`: one shell word each, for a
/// pre-tool-use rule that names `commands`.
pub fn keys(c: &mut Check<'_>, stop: bool, commands: Option<&[Vec<String>]>) -> Option<Words> {
    let mut ok = true;
    let mut out = Words::default();
    for key in ["command_has", "command_lacks"] {
        let Some(found) = strings(c, key) else {
            ok = false;
            continue;
        };
        if found.is_empty() {
            continue;
        }
        let refused = match (stop, commands) {
            (true, _) => Some("a stop rule names no commands"),
            (false, Some([])) => Some("this rule names no commands"),
            (false, _) => None,
        };
        if let Some(label) = refused {
            let why = format!("`{key}` is used by a pre-tool-use rule that names commands");
            ok &= !c.not_here(key, why, label);
            continue;
        }
        for w in &found {
            if w.str().is_empty() || w.str().contains(char::is_whitespace) {
                let why = format!("{key} word {:?} is not one shell word", w.str());
                c.error("value.form", Some(w.span), why)
                    .label("one word, no blank");
                ok = false;
            }
        }
        let words = found.into_iter().map(|w| w.value.text).collect();
        match key {
            "command_has" => out.has = words,
            _ => out.lacks = words,
        }
    }
    ok.then_some(out)
}

/// Whether `word` is a redirection operator written apart from its target
/// (`2>`, `>>`, `<`, `&>`): digits, then `<`, `>`, `&` or `|` only.
fn operator(word: &str) -> bool {
    let rest = word.trim_start_matches(|c: char| c.is_ascii_digit());
    !rest.is_empty()
        && rest.contains(['<', '>'])
        && rest.chars().all(|c| matches!(c, '<' | '>' | '&' | '|'))
}

/// The words of `inv` after its first `skip`, each with whether it was
/// read; a redirection operator written apart is joined to the next word.
pub fn after(inv: &Invocation, expands: &[bool], skip: usize) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = Vec::new();
    let mut pending: Option<(String, bool)> = None;
    for (i, word) in inv.words.iter().enumerate().skip(skip) {
        let read = !expands.get(i).copied().unwrap_or(true);
        let (text, read) = match pending.take() {
            Some((op, op_read)) => (format!("{op}{word}"), op_read && read),
            None => (word.clone(), read),
        };
        if operator(&text) && inv.words.get(i + 1).is_some() {
            pending = Some((text, read));
        } else {
            out.push((text, read));
        }
    }
    out.extend(pending);
    out
}

/// Whether `rule` judges `inv`, which it names, and the doubt it was kept
/// on, when a word did not read: `None` when it does not judge it.
pub fn judged(rule: &Rule, inv: &Invocation, expands: &[bool]) -> Option<Option<String>> {
    if rule.words.is_empty() {
        return Some(None);
    }
    let skip = rule
        .commands
        .iter()
        .find(|c| crate::shell::matches(c, &inv.words))
        .map_or(0, Vec::len);
    let words = after(inv, expands, skip);
    let bytes =
        |all: &[String]| -> Vec<Vec<u8>> { all.iter().map(|w| w.as_bytes().to_vec()).collect() };
    let read: Vec<Vec<u8>> = (words.iter().filter(|(_, r)| *r))
        .map(|(w, _)| w.as_bytes().to_vec())
        .collect();
    let unread = words.iter().find(|(_, r)| !*r).map(|(w, _)| w.as_str());
    let valued = valued_word(&has_and_lacks(&rule.words), &read);
    let (has, lacks) = (bytes(&rule.words.has), bytes(&rule.words.lacks));
    if !in_word_scope(&has, &lacks, &read, unread.is_none()) {
        return None;
    }
    let doubt = match (unread, valued.as_deref()) {
        (Some(w), _) => Some((w, "is not read")),
        (None, Some(w)) => Some((w, "has a value")),
        (None, None) => None,
    };
    Some(doubt.map(|(word, why)| {
        let listed = match rule.words.has.is_empty() {
            true => &rule.words.lacks,
            false => &rule.words.has,
        };
        format!(
            "cannot tell whether {} holds {}: {word:?} {why}",
            inv.words.get(..skip).unwrap_or_default().join(" "),
            listed.join(" or ")
        )
    }))
}

/// Both lists as bytes.
fn has_and_lacks(words: &Words) -> Vec<Vec<u8>> {
    (words.has.iter().chain(&words.lacks))
        .map(|w| w.as_bytes().to_vec())
        .collect()
}

/// A read word that is a listed word followed by `=` and a value and is no
/// listed word exactly: a doubt, never a miss (`word_fact`, proved).
fn valued_word(listed: &[Vec<u8>], read: &[Vec<u8>]) -> Option<String> {
    let exact = |w: &Vec<u8>| writfold_core::rulescope::listed_names(listed, w, false);
    let valued = |w: &Vec<u8>| writfold_core::rulescope::listed_names(listed, w, true);
    read.iter()
        .find(|w| !exact(w) && valued(w))
        .map(|w| String::from_utf8_lossy(w).into_owned())
}

/// Whether a tool name in a guarding list is a name, or a name ending in
/// one `*`.
pub fn tool_pattern(name: &str) -> bool {
    match name.strip_suffix('*') {
        Some(rest) => !rest.contains('*'),
        None => !name.contains('*'),
    }
}

/// Whether each tool name of a list is well formed: in a guarding list
/// (`patterns`), a `*` only as the last character, which takes every name
/// that begins with the rest; in a pass list (`local_tools`), no `*` at
/// all, since a pass list would then pass a tool nobody has looked at.
pub fn tool_names(c: &mut Check<'_>, key: &str, names: &[Spanned<Text>], patterns: bool) -> bool {
    let mut ok = true;
    for n in names {
        let fits = match patterns {
            true => tool_pattern(n.str()),
            false => !n.str().contains('*'),
        };
        if !fits {
            let (why, label) = match patterns {
                true => (
                    format!("{key} name {:?} may hold one `*`, at its end", n.str()),
                    "a `*` before the end",
                ),
                false => (
                    format!(
                        "`{key}` names tools one by one, and {:?} is a pattern",
                        n.str()
                    ),
                    "a pattern in a pass list",
                ),
            };
            c.error("value.form", Some(n.span), why).label(label);
            ok = false;
        }
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::Dir;

    fn inv(words: &[&str]) -> Invocation {
        Invocation {
            words: words.iter().map(|w| (*w).to_owned()).collect(),
            dir: Dir::At("/".into()),
            partial: false,
            unread: false,
        }
    }

    #[test]
    fn a_redirection_written_apart_is_compared_joined() {
        let i = inv(&["grep", "x", "f", "2>", "/dev/null"]);
        let words = after(&i, &[false; 5], 1);
        let texts: Vec<&str> = words.iter().map(|(w, _)| w.as_str()).collect();
        assert_eq!(texts, ["x", "f", "2>/dev/null"]);
        let i = inv(&["cat", "f", ">>", "$OUT"]);
        let words = after(&i, &[false, false, false, true], 1);
        assert_eq!(words.last(), Some(&(">>$OUT".to_owned(), false)));
        let i = inv(&["cat", "2>"]);
        assert_eq!(after(&i, &[false, false], 1), [("2>".to_owned(), true)]);
        assert!(
            !operator("x>y")
                && !operator("2")
                && operator("&>")
                && operator(">|")
                && !operator("2>&1")
        );
    }
}
