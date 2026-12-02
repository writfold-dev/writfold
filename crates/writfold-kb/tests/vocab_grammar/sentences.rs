//! Random files from the page's grammar (#303): the keys a file rule
//! lists, each at most once (the required ones always), the tables it
//! allows, and every value sampled from its production.
use super::ebnf::{E, Grammar};
use super::ebnf_sample::Rng;
use std::collections::BTreeSet;

enum Piece {
    Lit(String),
    Val(String),
    Bare(String),
}

fn quote(text: &str) -> String {
    let escaped: String = text
        .chars()
        .flat_map(|c| match c {
            '"' | '\\' => vec!['\\', c],
            c => vec![c],
        })
        .collect();
    format!("\"{escaped}\"")
}

fn pieces(g: &Grammar, e: &E, rng: &mut Rng, out: &mut Vec<Piece>) {
    match e {
        E::Seq(v) => v.iter().for_each(|x| pieces(g, x, rng, out)),
        E::Alt(v) => {
            if let Some(x) = v.get(rng.below(v.len())) {
                pieces(g, x, rng, out);
            }
        }
        E::Rep(x, max) => {
            let n = rng.below(max.unwrap_or(2) + 1).min(2);
            (0..n).for_each(|_| pieces(g, x, rng, out));
        }
        E::Lit(s) => out.push(Piece::Lit(s.clone())),
        E::Sem(x) => out.push(Piece::Val(quote(&g.sample(x, rng, 0)))),
        E::Ref(n) if n == "String" => out.push(Piece::Val(quote(&format!("w{}", rng.below(5))))),
        E::Ref(n) if n == "Integer" => out.push(Piece::Val(rng.below(100).to_string())),
        E::Ref(n) => match g.rules.get(n) {
            Some(d) if !is_lexical(d) => pieces(g, d, rng, out),
            _ => out.push(Piece::Bare(g.sample(e, rng, 0))),
        },
        E::Class(..) | E::Diff(..) | E::Eof => out.push(Piece::Bare(g.sample(e, rng, 0))),
    }
}

/// A rule made of characters only has no `S(…)` in it.
fn is_lexical(e: &E) -> bool {
    match e {
        E::Sem(_) => false,
        E::Seq(v) | E::Alt(v) => v.iter().all(is_lexical),
        E::Rep(x, _) => is_lexical(x),
        _ => true,
    }
}

fn render(p: &[Piece]) -> String {
    let mut out = String::new();
    let mut last_val = false;
    for piece in p {
        let val = matches!(piece, Piece::Val(_));
        if val && last_val {
            out.push_str(", ");
        }
        last_val = val;
        match piece {
            Piece::Lit(s) if s == "=" => out.push_str(" = "),
            Piece::Lit(s) | Piece::Val(s) | Piece::Bare(s) => out.push_str(s),
        }
    }
    out
}

/// The key an alternative of a key rule is written with.
pub fn key_of(alt: &E) -> Option<&str> {
    match alt {
        E::Seq(v) => match v.first() {
            Some(E::Lit(k)) => Some(k),
            _ => None,
        },
        _ => None,
    }
}

fn alternatives<'g>(g: &'g Grammar, rule: &str) -> Vec<&'g E> {
    match g.rules.get(rule) {
        Some(E::Alt(v)) => v.iter().collect(),
        Some(e) => vec![e],
        None => Vec::new(),
    }
}

fn line(g: &Grammar, alt: &E, name: Option<(&str, &str)>, rng: &mut Rng) -> String {
    if let (Some(key), Some((word, stem))) = (key_of(alt), name)
        && key == word
    {
        return format!("{key} = {}\n", quote(stem));
    }
    let mut p = Vec::new();
    pieces(g, alt, rng, &mut p);
    let mut text = render(&p);
    text.push('\n');
    text
}

/// The lines a table body says: a key rule gives each of its keys at
/// most once, anything else is one entry written out.
fn body(g: &Grammar, e: &E, used: &mut BTreeSet<String>, rng: &mut Rng, text: &mut String) {
    match e {
        E::Seq(v) if v.iter().any(|x| matches!(x, E::Lit(s) if s == "=")) => {
            text.push_str(&line(g, e, None, rng));
        }
        E::Seq(v) => v.iter().for_each(|x| body(g, x, used, rng, text)),
        E::Rep(x, max) => {
            for _ in 0..rng.below(max.unwrap_or(2) + 1) {
                body(g, x, used, rng, text);
            }
        }
        E::Ref(r) if alternatives(g, r).len() > 1 => {
            let free: Vec<&E> = alternatives(g, r)
                .into_iter()
                .filter(|a| key_of(a).is_some_and(|k| !used.contains(k)))
                .collect();
            if let Some(alt) = free.get(rng.below(free.len())) {
                used.extend(key_of(alt).map(str::to_owned));
                text.push_str(&line(g, alt, None, rng));
            }
        }
        other => text.push_str(&line(g, other, None, rng)),
    }
}

/// A table: its header, then its body; a field has its `type` first.
fn table(g: &Grammar, rule: &str, rng: &mut Rng) -> String {
    let Some(E::Seq(items)) = g.rules.get(rule) else {
        return String::new();
    };
    let close = items
        .iter()
        .position(|x| matches!(x, E::Lit(s) if s == "]"))
        .unwrap_or(0);
    let mut head = Vec::new();
    items[..=close]
        .iter()
        .for_each(|x| pieces(g, x, rng, &mut head));
    let mut text = render(&head) + "\n";
    let mut used: BTreeSet<String> = BTreeSet::new();
    if rule == "FieldTable"
        && let Some(alt) = alternatives(g, "FieldLine")
            .into_iter()
            .find(|a| key_of(a) == Some("type"))
    {
        used.insert("type".into());
        text.push_str(&line(g, alt, None, rng));
    }
    items[close + 1..]
        .iter()
        .for_each(|x| body(g, x, &mut used, rng, &mut text));
    text
}

/// One random file of the kind `root` names, named `stem`: `name_key` is
/// the key that holds the stem.
pub fn file(g: &Grammar, root: &str, name_key: &str, stem: &str, rng: &mut Rng) -> String {
    let Some(E::Seq(parts)) = g.rules.get(root) else {
        return String::new();
    };
    let mut text = String::new();
    for part in parts {
        let E::Rep(inner, _) = part else { continue };
        let E::Ref(name) = inner.as_ref() else {
            continue;
        };
        if name.ends_with("Key") {
            let keys = super::lex::required(root);
            for alt in alternatives(g, name) {
                let must = key_of(alt).is_some_and(|k| keys.contains(&k));
                if must || rng.below(2) == 0 {
                    text.push_str(&line(g, alt, Some((name_key, stem)), rng));
                }
            }
        } else {
            for _ in 0..rng.below(3) {
                text.push_str(&table(g, name, rng));
            }
        }
    }
    text
}
