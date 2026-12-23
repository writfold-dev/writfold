//! Reading a definition file with the page's grammar (#303): the `Doc`
//! rule accepts the characters, the `Gap`, `Key`, `Value` and `Item` rules
//! cut it into the lexemes the file rules are written over, and the side
//! conditions the page states in prose (a key once, an integer in 64
//! bits, an array of one kind, an escape that is a scalar value, the
//! required keys, a description that is not blank) are checked here.
use super::ebnf::{Grammar, Tok, chars, string, word};
use std::collections::BTreeSet;

type Out<T> = Result<T, String>;

/// The escapes of a basic string, decoded; a block drops its first line
/// break.
pub fn decode(raw: &str) -> Out<String> {
    let (body, escapes) = if let Some(b) = raw.strip_prefix("\"\"\"") {
        (b.strip_suffix("\"\"\"").unwrap_or(b), true)
    } else if let Some(b) = raw.strip_prefix("'''") {
        (b.strip_suffix("'''").unwrap_or(b), false)
    } else if let Some(b) = raw.strip_prefix('"') {
        (b.strip_suffix('"').unwrap_or(b), true)
    } else {
        let b = raw.strip_prefix('\'').unwrap_or(raw);
        (b.strip_suffix('\'').unwrap_or(b), false)
    };
    let block = raw.starts_with("\"\"\"") || raw.starts_with("'''");
    let body = match block {
        true => body
            .strip_prefix("\r\n")
            .or_else(|| body.strip_prefix('\n'))
            .unwrap_or(body),
        false => body,
    };
    if !escapes {
        return Ok(body.to_owned());
    }
    let mut out = String::new();
    let mut it = body.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let e = it.next().ok_or("a dangling backslash")?;
        out.push(match e {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            'b' => '\u{8}',
            'f' => '\u{c}',
            '"' | '\\' => e,
            'u' | 'U' => {
                let width = if e == 'u' { 4 } else { 8 };
                let digits: String = it.by_ref().take(width).collect();
                let n = u32::from_str_radix(&digits, 16).map_err(|x| x.to_string())?;
                char::from_u32(n).ok_or("an escape is not a Unicode scalar value")?
            }
            other => return Err(format!("no escape \\{other}")),
        });
    }
    Ok(out)
}

fn lexeme(raw: &str) -> Out<Tok> {
    match raw.starts_with(['"', '\'']) {
        true => Ok(string(raw, decode(raw)?)),
        false if matches!(raw, "true" | "false") => Ok(word(raw)),
        false => {
            let digits: String = raw.chars().filter(|c| *c != '_').collect();
            digits
                .parse::<i64>()
                .map_err(|e| format!("{raw} does not fit in 64 bits: {e}"))?;
            Ok(word(raw))
        }
    }
}

fn skip(g: &Grammar, ch: &[Tok], at: usize) -> usize {
    g.longest("Gap", ch, at).unwrap_or(at)
}

fn text(ch: &[Tok], from: usize, to: usize) -> String {
    ch[from..to].iter().map(|t| t.raw.as_str()).collect()
}

fn array(g: &Grammar, ch: &[Tok], from: usize, key: &str, out: &mut Vec<Tok>) -> Out<usize> {
    out.push(word("["));
    let mut at = from + 1;
    let mut kinds = BTreeSet::new();
    loop {
        at = skip(g, ch, at);
        if ch.get(at).is_some_and(|t| t.raw == "]") {
            out.push(word("]"));
            return Ok(at + 1);
        }
        let end = g.longest("Item", ch, at).ok_or("an array item")?;
        let t = lexeme(&text(ch, at, end))?;
        kinds.insert(t.dec.is_some());
        let ends = t.dec.as_deref().and_then(|d| d.split_once("->"));
        if matches!(key, "edges" | "past" | "never" | "through")
            && let Some((from, to)) = ends
            && from.trim() == to.split_whitespace().next().unwrap_or("")
        {
            return Err("an edge joins a state to itself".into());
        }
        if kinds.len() > 1 {
            return Err("an array of mixed kinds".into());
        }
        out.push(t);
        at = skip(g, ch, end);
        if ch.get(at).is_some_and(|t| t.raw == ",") {
            at += 1;
        }
    }
}

/// The lexemes of a file the `Doc` rule accepts: `None` when it does not,
/// `Err` when a side condition fails.
pub fn tokens(g: &Grammar, source: &str) -> Option<Out<(Vec<Tok>, BTreeSet<String>)>> {
    let ch = chars(source);
    if !g.accepts("Doc", &ch) {
        return None;
    }
    Some(entries(g, &ch))
}

fn entries(g: &Grammar, ch: &[Tok]) -> Out<(Vec<Tok>, BTreeSet<String>)> {
    let mut out = Vec::new();
    let (mut scopes, mut top): (Vec<String>, BTreeSet<String>) = (Vec::new(), BTreeSet::new());
    let mut table: Option<(String, BTreeSet<String>)> = None;
    let mut done: Vec<(String, BTreeSet<String>)> = Vec::new();
    let mut lists: BTreeSet<String> = BTreeSet::new();
    let mut at = skip(g, ch, 0);
    while at < ch.len() {
        if ch[at].raw == "[" {
            let close = (at..ch.len())
                .find(|i| ch[*i].raw == "]")
                .ok_or("a header")?;
            let head = text(ch, at + 1, close);
            if scopes.contains(&head) {
                return Err(format!("table {head} twice"));
            }
            scopes.push(head.clone());
            out.push(word("["));
            for (n, part) in head.split('.').enumerate() {
                if n > 0 {
                    out.push(word("."));
                }
                let part = part.trim();
                out.push(lexeme(part).or_else(|_| Ok::<Tok, String>(word(part)))?);
            }
            out.push(word("]"));
            done.extend(table.replace((head, BTreeSet::new())));
            at = skip(g, ch, close + 1);
            continue;
        }
        let rule = if table.is_some() { "TableKey" } else { "Key" };
        let end = g.longest(rule, ch, at).ok_or("a key")?;
        let key = text(ch, at, end);
        let name = decode(&key).unwrap_or(key.clone());
        let seen = table.as_mut().map_or(&mut top, |t| &mut t.1);
        if !seen.insert(name.clone()) {
            return Err(format!("{name} twice"));
        }
        out.push(match key.starts_with(['"', '\'']) {
            true => string(&key, name.clone()),
            false => word(&key),
        });
        out.push(word("="));
        let mut p = end;
        while ch.get(p).is_some_and(|t| t.raw == " " || t.raw == "\t") {
            p += 1;
        }
        p += 1;
        while ch.get(p).is_some_and(|t| t.raw == " " || t.raw == "\t") {
            p += 1;
        }
        at = match ch.get(p).is_some_and(|t| t.raw == "[") {
            true => array(g, ch, p, &name, &mut out)?,
            false => {
                let end = g.longest("Value", ch, p).ok_or("a value")?;
                out.push(lexeme(&text(ch, p, end))?);
                end
            }
        };
        let listed = name == "type" && out.last().is_some_and(|t| t.dec.as_deref() == Some("list"));
        if let (true, Some((head, _))) = (listed, &table) {
            lists.insert(head.clone());
        }
        at = skip(g, ch, at);
    }
    done.extend(table);
    if let Some((head, _)) = done
        .iter()
        .find(|(h, keys)| h.starts_with("field.") && !keys.contains("type"))
    {
        return Err(format!("table {head} has no type"));
    }
    if done
        .iter()
        .any(|(h, keys)| lists.contains(h) && !keys.contains("items"))
    {
        return Err("a list has no items".into());
    }
    Ok((out, top))
}

/// The keys each kind of file must have, and the one that names it.
pub fn required(root: &str) -> &'static [&'static str] {
    match root {
        "KindFile" => &["schema", "kind", "description"],
        "RelationFile" => &["schema", "relation", "description"],
        _ => &["schema", "lifecycle", "states", "edges"],
    }
}

/// Whether the page's grammar, with its side conditions, accepts `source`
/// as a file of the kind `root` names.
pub fn accepts(g: &Grammar, root: &str, source: &str) -> bool {
    let Some(Ok((toks, top))) = tokens(g, source) else {
        return false;
    };
    let keys_ok = required(root).iter().all(|k| top.contains(*k));
    let blank = toks.windows(3).any(|w| {
        w[0].raw == "description" && w[2].dec.as_ref().is_some_and(|d| d.trim().is_empty())
    });
    // `pairs` is written instead of `from` and `to`.
    let both = top.contains("pairs") && (top.contains("from") || top.contains("to"));
    keys_ok && !blank && !both && g.accepts(root, &toks)
}
