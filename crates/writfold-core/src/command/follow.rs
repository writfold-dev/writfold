//! Reading through what a command runs (#714): a shell's literal `-c`
//! argument, `eval` of literal words, a command substitution with literal
//! text, and the inner command of `xargs`, `find -exec`, `watch`,
//! `timeout` and `nice`. A runner that introduces what it runs with a flag
//! (`sh -c`, `find -exec`) stays a command of the call, up to that flag (#818). What is read becomes members of the call, to a
//! depth of [`MAX_DEPTH`]; what is not (a word with an expansion where a
//! program or script is read, a substitution that does not end) stays as
//! it was, and the invocation says so (`unread`).
use super::invoke::{invocation, read_at};
use super::{Invocation, Word};
#[cfg(test)]
mod tests;
use alloc::string::String;
use alloc::vec::Vec;

/// How many levels of "a command inside a command" are read.
pub const MAX_DEPTH: usize = 4;

type Pair = (Invocation, Vec<bool>);

/// What an invocation runs.
enum Inner {
    /// Text read as a command list.
    Script(String),
    /// A command whose first words are known and the rest not all read.
    Words(Vec<String>, Vec<bool>),
}

/// The members `pair` stands for: what its substitutions run, then what it
/// runs through, or itself.
pub(super) fn through(pair: Pair, home: Option<&str>, depth: usize) -> Vec<Pair> {
    let (mut inv, ex) = pair;
    let mut out: Vec<Pair> = Vec::new();
    let mut unread = false;
    for (word, expands) in inv.words.iter().zip(&ex) {
        if !*expands || !(word.contains("$(") || word.contains('`')) {
            continue;
        }
        match substitutions(word) {
            Some(scripts) if depth < MAX_DEPTH => {
                for script in scripts {
                    out.extend(read_at(&script, &inv.dir, home, depth.saturating_add(1)));
                }
            }
            _ => unread = true,
        }
    }
    inv.unread = unread;
    let next = depth.saturating_add(1);
    let ran = inner(&inv.words, &ex).filter(|_| depth < MAX_DEPTH);
    if let Some((_, Some(start))) = &ran {
        // A runner that introduces what it runs with a flag (`sh -c`,
        // `find -exec`) is a command of the call too, with the words up to
        // and including that flag (#818).
        let mut runner = inv.clone();
        runner.words.truncate(*start);
        let mut flags = ex.clone();
        flags.truncate(*start);
        out.push((runner, flags));
    }
    match ran.map(|(inner, _)| inner) {
        Some(Inner::Script(script)) => out.extend(read_at(&script, &inv.dir, home, next)),
        Some(Inner::Words(words, flags)) => {
            let found = words_of(&words, &flags);
            let (mut inside, flags) = invocation(&found, &inv.dir, home);
            inside.partial = true;
            // What the runner adds after them is not read, whatever they are.
            for (mut each, flags) in through((inside, flags), home, next) {
                each.partial = true;
                out.push((each, flags));
            }
        }
        None => out.push((inv, ex)),
    }
    out
}

fn words_of(words: &[String], flags: &[bool]) -> Vec<Word> {
    words
        .iter()
        .zip(flags)
        .map(|(text, expands)| Word {
            text: text.clone(),
            expands: *expands,
            ..Word::default()
        })
        .collect()
}

/// Index of the first word that is not an option, skipping the value of
/// each option in `valued`.
fn after_options(words: &[String], from: usize, valued: &[&str]) -> usize {
    let mut i = from;
    while let Some(word) = words.get(i) {
        if !word.starts_with('-') || word == "-" {
            break;
        }
        i = i.saturating_add(if valued.contains(&word.as_str()) {
            2
        } else {
            1
        });
    }
    i
}

fn rest(words: &[String], flags: &[bool], at: usize) -> Option<(Inner, Option<usize>)> {
    let tail = words.get(at..).filter(|t| !t.is_empty())?;
    let flags = flags.get(at..).unwrap_or_default().to_vec();
    Some((Inner::Words(tail.to_vec(), flags), None))
}

/// What `words` run, and the index just past the flag that introduces it
/// when there is one.
fn inner(words: &[String], flags: &[bool]) -> Option<(Inner, Option<usize>)> {
    let name = words.first()?.as_str();
    let literal = |i: usize| flags.get(i).is_some_and(|e| !*e);
    match name {
        "bash" | "sh" | "zsh" | "dash" | "ksh" => {
            let at = words.iter().position(|w| w == "-c")?;
            let options = words.get(1..at)?.iter().all(|w| w.starts_with('-'));
            let next = at.saturating_add(1);
            let script = words.get(next)?;
            (options && literal(next)).then(|| (Inner::Script(script.clone()), Some(next)))
        }
        "eval" => {
            let args = words.get(1..).filter(|a| !a.is_empty())?;
            (1..words.len())
                .all(literal)
                .then(|| (Inner::Script(args.join(" ")), None))
        }
        "timeout" => rest(
            words,
            flags,
            after_options(words, 1, &["-s", "-k"]).saturating_add(1),
        ),
        "nice" => rest(words, flags, after_options(words, 1, &["-n"])),
        "watch" => rest(words, flags, after_options(words, 1, &["-n", "--interval"])),
        "xargs" => rest(
            words,
            flags,
            after_options(
                words,
                1,
                &["-n", "-I", "-P", "-d", "-L", "-s", "-E", "-a", "-J"],
            ),
        ),
        "find" => {
            let at = words
                .iter()
                .position(|w| matches!(w.as_str(), "-exec" | "-execdir" | "-ok" | "-okdir"))?;
            let start = at.saturating_add(1);
            let end = words
                .iter()
                .skip(start)
                .position(|w| w == ";" || w == "+")
                .map_or(words.len(), |k| k.saturating_add(start));
            let body = words.get(start..end).filter(|b| !b.is_empty())?;
            let flags = flags.get(start..end).unwrap_or_default().to_vec();
            Some((Inner::Words(body.to_vec(), flags), Some(start)))
        }
        _ => None,
    }
}

/// The command lists a word runs as substitutions, `$(…)` and backquotes;
/// `None` when one does not end or is not text a reader can follow.
/// `$((…))` is arithmetic and runs nothing.
fn substitutions(word: &str) -> Option<Vec<String>> {
    let chars: Vec<char> = word.chars().collect();
    let mut found = Vec::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let next = chars.get(i.saturating_add(1)).copied();
        if c == '$' && next == Some('(') {
            if chars.get(i.saturating_add(2)) == Some(&'(') {
                i = i.saturating_add(3);
                continue;
            }
            let start = i.saturating_add(2);
            let end = close(&chars, start)?;
            found.push(chars.get(start..end)?.iter().collect());
            i = end.saturating_add(1);
        } else if c == '`' {
            let start = i.saturating_add(1);
            let len = chars.get(start..)?.iter().position(|c| *c == '`')?;
            let end = start.saturating_add(len);
            found.push(chars.get(start..end)?.iter().collect());
            i = end.saturating_add(1);
        } else {
            i = i.saturating_add(1);
        }
    }
    Some(found)
}

/// The index of the `)` that ends a `$(` whose text begins at `from`:
/// parentheses balance outside quotes and here-document bodies.
fn close(chars: &[char], from: usize) -> Option<usize> {
    let (mut depth, mut i) = (1usize, from);
    let mut heredoc: Option<String> = None;
    while let Some(&c) = chars.get(i) {
        match c {
            '\\' => i = i.saturating_add(1),
            '\'' => {
                i = chars
                    .get(i.saturating_add(1)..)?
                    .iter()
                    .position(|c| *c == '\'')?
                    .saturating_add(i.saturating_add(1))
            }
            '"' => i = double_end(chars, i.saturating_add(1))?,
            '(' => depth = depth.saturating_add(1),
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(i);
                }
            }
            '<' if chars.get(i.saturating_add(1)) == Some(&'<')
                && chars.get(i.saturating_add(2)) != Some(&'<') =>
            {
                let (word, after) = delimiter(chars, i.saturating_add(2));
                heredoc = Some(word);
                i = after.saturating_sub(1);
            }
            '\n' => {
                if let Some(word) = heredoc.take() {
                    i = skip_body(chars, i.saturating_add(1), &word)?.saturating_sub(1);
                }
            }
            _ => {}
        }
        i = i.saturating_add(1);
    }
    None
}

/// The index after the closing `"` of a double-quoted run from `from`.
fn double_end(chars: &[char], from: usize) -> Option<usize> {
    let mut i = from;
    while let Some(&c) = chars.get(i) {
        match c {
            '\\' => i = i.saturating_add(1),
            '"' => return Some(i),
            _ => {}
        }
        i = i.saturating_add(1);
    }
    None
}

/// The delimiter word after `<<` (or `<<-`, quotes removed) and the index
/// after it.
fn delimiter(chars: &[char], from: usize) -> (String, usize) {
    let mut i = from;
    if chars.get(i) == Some(&'-') {
        i = i.saturating_add(1);
    }
    let mut word = String::new();
    while let Some(&c) = chars.get(i) {
        match c {
            '\'' | '"' => {}
            ' ' | '\t' | '\n' | ')' | ';' | '&' | '|' => break,
            other => word.push(other),
        }
        i = i.saturating_add(1);
    }
    (word, i)
}

/// The index just after the line that ends a here-document body.
fn skip_body(chars: &[char], from: usize, word: &str) -> Option<usize> {
    let mut i = from;
    loop {
        let len = chars.get(i..)?.iter().position(|c| *c == '\n');
        let end = len.map_or(chars.len(), |l| l.saturating_add(i));
        let line: String = chars.get(i..end)?.iter().collect();
        if line.trim_start_matches('\t') == word {
            return Some(end);
        }
        if len.is_none() {
            return None;
        }
        i = end.saturating_add(1);
    }
}
