//! Sampling the strings a rule derives (#303).
use super::ebnf::{E, Grammar, chars};

// ---- sampling ----

pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    pub fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % (n.max(1) as u64)).unwrap_or(0)
    }
}

const POOL: &str = "abcxyz019-_./ #:'\u{e9}";

impl Grammar {
    /// A random string the expression derives, over characters.
    pub fn sample(&self, e: &E, rng: &mut Rng, depth: usize) -> String {
        match e {
            E::Alt(v) => v
                .get(rng.below(v.len()))
                .map(|x| self.sample(x, rng, depth + 1))
                .unwrap_or_default(),
            E::Seq(v) => v.iter().map(|x| self.sample(x, rng, depth + 1)).collect(),
            E::Rep(x, max) => {
                let top = max.unwrap_or(3).min(if depth > 10 { 0 } else { 3 });
                let n = rng.below(top + 1);
                (0..n).map(|_| self.sample(x, rng, depth + 1)).collect()
            }
            E::Lit(s) => s.clone(),
            E::Class(neg, items) => class_char(*neg, items, rng).to_string(),
            E::Ref(n) if n == "Sp" => " ".into(),
            E::Ref(n) => self
                .rules
                .get(n)
                .map(|d| self.sample(d, rng, depth + 1))
                .unwrap_or_default(),
            E::Sem(x) => self.sample(x, rng, depth + 1),
            E::Diff(a, b) => {
                for _ in 0..30 {
                    let s = self.sample(a, rng, depth + 1);
                    let t = chars(&s);
                    if !self.ends(b, &t, 0).contains(&t.len()) {
                        return s;
                    }
                }
                self.sample(a, rng, depth + 1)
            }
            E::Eof => String::new(),
        }
    }
}

fn class_char(neg: bool, items: &[(char, char)], rng: &mut Rng) -> char {
    let inside = |c: char| items.iter().any(|(lo, hi)| (*lo..=*hi).contains(&c));
    if neg {
        let pool: Vec<char> = POOL.chars().filter(|c| !inside(*c)).collect();
        return pool.get(rng.below(pool.len())).copied().unwrap_or('a');
    }
    let (lo, hi) = items
        .get(rng.below(items.len()))
        .copied()
        .unwrap_or(('a', 'a'));
    let span = (hi as u32).saturating_sub(lo as u32).min(200);
    char::from_u32(lo as u32 + u32::try_from(rng.below(span as usize + 1)).unwrap_or(0))
        .unwrap_or(lo)
}
