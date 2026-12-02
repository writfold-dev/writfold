//! A small recogniser for the W3C EBNF blocks of
//! `docs/writfold/vocabulary-grammar.md` (#303), and a sampler for the
//! sentences they describe. Test only. The input is a list of tokens: one
//! per character for the lexical rules, one per lexeme for the file rules
//! (a key, `=`, a string with its decoded text, an integer, `[`, `]`).
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub enum E {
    Alt(Vec<E>),
    Seq(Vec<E>),
    /// `e*`, or `e?` with a maximum of one.
    Rep(Box<E>, Option<usize>),
    Lit(String),
    Class(bool, Vec<(char, char)>),
    Ref(String),
    /// `S(X)` and `K(X)`: a string whose decoded text matches `X`.
    Sem(Box<E>),
    Diff(Box<E>, Box<E>),
    Eof,
}

#[derive(Clone, Debug)]
pub struct Tok {
    pub raw: String,
    pub dec: Option<String>,
    pub ch: bool,
}

pub fn chars(text: &str) -> Vec<Tok> {
    let one = |c: char| Tok {
        raw: c.to_string(),
        dec: None,
        ch: true,
    };
    text.chars().map(one).collect()
}

pub fn word(raw: &str) -> Tok {
    Tok {
        raw: raw.to_owned(),
        dec: None,
        ch: false,
    }
}

pub fn string(raw: &str, dec: String) -> Tok {
    Tok {
        raw: raw.to_owned(),
        dec: Some(dec),
        ch: false,
    }
}

// ---- matching ----

pub struct Grammar {
    pub rules: BTreeMap<String, E>,
    structural: BTreeSet<String>,
}

fn refs(e: &E, out: &mut Vec<String>, sem: &mut bool) {
    match e {
        E::Alt(v) | E::Seq(v) => v.iter().for_each(|x| refs(x, out, sem)),
        E::Rep(x, _) => refs(x, out, sem),
        E::Diff(a, b) => {
            refs(a, out, sem);
            refs(b, out, sem);
        }
        E::Sem(_) => *sem = true,
        E::Ref(n) => out.push(n.clone()),
        E::Lit(_) | E::Class(..) | E::Eof => {}
    }
}

fn one(i: usize) -> BTreeSet<usize> {
    BTreeSet::from([i])
}

impl Grammar {
    /// The rules of `blocks` in order; a later rule of a name replaces an
    /// earlier one (the page says so: "these replace the shipped ones").
    pub fn new(blocks: &[String]) -> Result<Self, String> {
        let mut map = BTreeMap::new();
        for b in blocks {
            map.extend(super::ebnf_parse::rules(b)?);
        }
        let mut structural: BTreeSet<String> = BTreeSet::new();
        loop {
            let before = structural.len();
            for (name, e) in &map {
                let (mut found, mut sem) = (Vec::new(), false);
                refs(e, &mut found, &mut sem);
                if sem || found.iter().any(|n| structural.contains(n)) {
                    structural.insert(name.clone());
                }
            }
            if structural.len() == before {
                break;
            }
        }
        Ok(Self {
            rules: map,
            structural,
        })
    }

    /// Every rule name the rules `from` use, directly or not.
    pub fn reachable(&self, from: &[&str]) -> BTreeSet<String> {
        let mut seen: BTreeSet<String> = BTreeSet::new();
        let mut todo: Vec<String> = from.iter().map(|s| (*s).to_owned()).collect();
        while let Some(n) = todo.pop() {
            if !seen.insert(n.clone()) {
                continue;
            }
            if let Some(e) = self.rules.get(&n) {
                let (mut found, mut sem) = (Vec::new(), false);
                refs(e, &mut found, &mut sem);
                todo.extend(found);
            }
        }
        seen
    }

    pub fn accepts(&self, rule: &str, t: &[Tok]) -> bool {
        self.ends(&E::Ref(rule.to_owned()), t, 0).contains(&t.len())
    }

    /// The longest match of `rule` at `at`, in characters.
    pub fn longest(&self, rule: &str, t: &[Tok], at: usize) -> Option<usize> {
        self.ends(&E::Ref(rule.to_owned()), t, at).last().copied()
    }

    pub fn ends(&self, e: &E, t: &[Tok], i: usize) -> BTreeSet<usize> {
        match e {
            E::Alt(v) => v.iter().flat_map(|x| self.ends(x, t, i)).collect(),
            E::Seq(v) => v.iter().fold(one(i), |at, x| {
                at.iter().flat_map(|j| self.ends(x, t, *j)).collect()
            }),
            E::Rep(x, max) => self.rep(x, *max, t, i),
            E::Lit(s) => lit(s, t, i),
            E::Class(neg, items) => match t.get(i) {
                Some(k)
                    if k.ch
                        && k.raw.chars().next().is_some_and(|c| {
                            items.iter().any(|(lo, hi)| (*lo..=*hi).contains(&c)) != *neg
                        }) =>
                {
                    one(i + 1)
                }
                _ => BTreeSet::new(),
            },
            E::Eof if i == t.len() => one(i),
            E::Eof => BTreeSet::new(),
            E::Sem(x) => match t.get(i) {
                Some(Tok {
                    dec: Some(d),
                    ch: false,
                    ..
                }) => {
                    let inner = chars(d);
                    if self.ends(x, &inner, 0).contains(&inner.len()) {
                        one(i + 1)
                    } else {
                        BTreeSet::new()
                    }
                }
                _ => BTreeSet::new(),
            },
            E::Diff(a, b) => self
                .ends(a, t, i)
                .into_iter()
                .filter(|j| !self.ends(b, &t[..*j], i).contains(j))
                .collect(),
            E::Ref(n) => self.reference(n, t, i),
        }
    }

    fn rep(&self, x: &E, max: Option<usize>, t: &[Tok], i: usize) -> BTreeSet<usize> {
        let mut all = one(i);
        let mut cur = one(i);
        let mut n = 0;
        while max.is_none_or(|m| n < m) {
            let next: BTreeSet<usize> = cur.iter().flat_map(|j| self.ends(x, t, *j)).collect();
            if next.is_subset(&all) {
                break;
            }
            all.extend(&next);
            cur = next;
            n += 1;
        }
        all
    }

    fn reference(&self, name: &str, t: &[Tok], i: usize) -> BTreeSet<usize> {
        if name == "Sp" {
            let ok = t
                .get(i)
                .is_some_and(|k| k.ch && k.raw.chars().all(char::is_whitespace));
            return if ok { one(i + 1) } else { BTreeSet::new() };
        }
        let Some(def) = self.rules.get(name) else {
            return BTreeSet::new();
        };
        match t.get(i) {
            Some(k) if !k.ch && !self.structural.contains(name) => {
                let inner = chars(&k.raw);
                if self.ends(def, &inner, 0).contains(&inner.len()) {
                    one(i + 1)
                } else {
                    BTreeSet::new()
                }
            }
            _ => self.ends(def, t, i),
        }
    }
}

fn lit(s: &str, t: &[Tok], i: usize) -> BTreeSet<usize> {
    let none = BTreeSet::new();
    let Some(k) = t.get(i) else {
        return if s.is_empty() { one(i) } else { none };
    };
    if !k.ch {
        return if k.dec.is_none() && k.raw == s {
            one(i + 1)
        } else {
            none
        };
    }
    let mut j = i;
    for c in s.chars() {
        match t.get(j) {
            Some(k) if k.ch && k.raw.starts_with(c) => j += 1,
            _ => return none,
        }
    }
    one(j)
}
