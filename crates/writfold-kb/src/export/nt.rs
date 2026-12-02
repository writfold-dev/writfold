//! N-Triples written by hand (#330): names minted under a base IRI,
//! literals escaped, blank nodes labelled by a digest of what they hold,
//! and every line sorted and printed once, so two runs are byte-equal and
//! a diff is a diff of facts. No RDF crate. Tested IO: it decides nothing.
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

pub const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
pub const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
pub const SH: &str = "http://www.w3.org/ns/shacl#";
pub const XSD: &str = "http://www.w3.org/2001/XMLSchema#";
/// The default base: nothing is minted under a web domain (#320).
pub const DEFAULT_BASE: &str = "urn:writfold:";

/// One term of a triple.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Term {
    Iri(String),
    Blank(String),
    /// A literal and its datatype IRI; `None` is a plain `xsd:string`.
    Lit(String, Option<String>),
}

impl Term {
    fn render(&self) -> String {
        match self {
            Term::Iri(iri) => format!("<{iri}>"),
            Term::Blank(label) => format!("_:{label}"),
            Term::Lit(text, None) => format!("\"{}\"", escape(text)),
            Term::Lit(text, Some(ty)) => format!("\"{}\"^^<{ty}>", escape(text)),
        }
    }
}

/// `prefix` and `local` as one IRI.
pub fn iri(prefix: &str, local: &str) -> Term {
    Term::Iri(format!("{prefix}{local}"))
}

pub fn text(value: &str) -> Term {
    Term::Lit(value.to_owned(), None)
}

pub fn int(value: i64) -> Term {
    Term::Lit(value.to_string(), Some(format!("{XSD}integer")))
}

pub fn boolean(value: bool) -> Term {
    Term::Lit(value.to_string(), Some(format!("{XSD}boolean")))
}

/// A JSON value no scalar datatype carries (null, a list, an object, a
/// number outside signed 64 bits), as its compact text typed `rdf:JSON`:
/// it fails every `sh:datatype` the profile writes, as the native reading
/// refuses it.
pub fn json(value: &serde_json::Value) -> Term {
    Term::Lit(value.to_string(), Some(format!("{RDF}JSON")))
}

/// A blank node labelled by the digest of `seed`.
pub fn blank(seed: &str) -> Term {
    let digest = crate::index::hex(&Sha256::digest(seed.as_bytes()));
    Term::Blank(format!("b{}", digest.get(..16).unwrap_or(&digest)))
}

/// A literal's text with `"`, `\` and control characters escaped.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => out.push(c),
        }
    }
    out
}

/// A name as the local part of an IRI: letters, digits and `-._~/:`
/// kept, every other byte percent-encoded (`%` too), so two names never
/// mint one IRI.
pub fn local(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for byte in name.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
                out.push(char::from(byte));
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// Whether `base` can start an absolute IRI in N-Triples: a scheme and
/// `:`, then no space, control character or `<>"{}|^`\`.
pub fn valid_base(base: &str) -> bool {
    let Some((scheme, _)) = base.split_once(':') else {
        return false;
    };
    let mut chars = scheme.chars();
    let first = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
    let rest = chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    let bad = |c: char| c.is_control() || c.is_whitespace() || "<>\"{}|^`\\".contains(c);
    first && rest && !base.chars().any(bad)
}

/// A set of triples, printed sorted.
#[derive(Default)]
pub struct Graph {
    lines: BTreeSet<String>,
}

impl Graph {
    pub fn add(&mut self, s: &Term, p: &Term, o: &Term) {
        let line = format!("{} {} {} .", s.render(), p.render(), o.render());
        self.lines.insert(line);
    }

    /// An RDF list of `items`, its nodes labelled from `seed`; its head.
    pub fn list(&mut self, seed: &str, items: &[Term]) -> Term {
        let nil = iri(RDF, "nil");
        let (first, rest) = (iri(RDF, "first"), iri(RDF, "rest"));
        let mut head = nil;
        for (i, item) in items.iter().enumerate().rev() {
            let node = blank(&format!("{seed}\nlist {i}"));
            self.add(&node, &first, item);
            self.add(&node, &rest, &head);
            head = node;
        }
        head
    }

    /// One triple per line, sorted, each once.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for line in &self.lines {
            out.push_str(line);
            out.push('\n');
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals_are_escaped() {
        assert_eq!(
            text("a \"b\" \\ c\nd\u{1}").render(),
            r#""a \"b\" \\ c\nd\u0001""#
        );
        assert_eq!(
            int(-3).render(),
            "\"-3\"^^<http://www.w3.org/2001/XMLSchema#integer>"
        );
    }

    #[test]
    fn names_never_merge() {
        assert_eq!(local("org/team"), "org/team");
        assert_eq!(local("a b"), "a%20b");
        assert_eq!(local("a%20b"), "a%2520b");
        assert_ne!(local("a b"), local("a%20b"));
        assert_eq!(local("é"), "%C3%A9");
    }

    #[test]
    fn a_base_is_an_absolute_iri_prefix() {
        assert!(valid_base(DEFAULT_BASE));
        assert!(valid_base("https://example.org/estate#"));
        for bad in ["", "writfold", "1x:", "urn:a b", "urn:<x>", ":x"] {
            assert!(!valid_base(bad), "{bad}");
        }
    }

    #[test]
    fn lines_are_sorted_and_unique() {
        let mut g = Graph::default();
        let (s, p) = (iri("urn:x:", "s"), iri("urn:x:", "p"));
        g.add(&s, &p, &text("b"));
        g.add(&s, &p, &text("a"));
        g.add(&s, &p, &text("a"));
        assert_eq!(
            g.text(),
            "<urn:x:s> <urn:x:p> \"a\" .\n<urn:x:s> <urn:x:p> \"b\" .\n"
        );
        let head = g.list("seed", &[int(1), int(2)]);
        assert!(matches!(head, Term::Blank(_)));
        assert_eq!(g.text().lines().count(), 6);
    }
}
