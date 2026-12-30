//! The `--where` expression (the `Where` production of
//! `docs/writfold/vocabulary-grammar.md`): clauses separated by spaces,
//! every one of which must hold. Tested parsing; a fault carries the
//! column (one-based, in characters) it was found at.
use std::fmt;
use writfold_core::query::Op;
use writfold_sources::diag::suggest::{did_you_mean, suggest};

/// What a field is compared with. A quoted value is always text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Literal {
    Int(i64),
    Text(String),
}

/// One test of a record.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Atom {
    /// The authored kind, or a kind below it.
    Is(String),
    /// The authored kind, exactly.
    Kind(String),
    State(Vec<String>),
    /// A link out over a relation, optionally to one record.
    Out(String, Option<String>),
    /// A link in over a relation, optionally from one record.
    In(String, Option<String>),
    Has(String),
    Field(String, Op, Literal),
    Fit(String),
}

/// An atom, maybe negated, and the column of the name it speaks of.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Clause {
    pub not: bool,
    pub atom: Atom,
    pub col: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Expr {
    pub clauses: Vec<Clause>,
}

/// Why an expression was refused, and where.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Fault {
    pub col: usize,
    pub message: String,
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "--where, column {}: {}", self.col, self.message)
    }
}

/// The target that stands for the record a gate run is bound to (#317). It
/// is replaced by [`Expr::bind`] before the expression is judged.
pub const RECORD: &str = "@record";

impl Expr {
    /// The column of the first `@record`, when the expression has one.
    pub fn record_col(&self) -> Option<usize> {
        self.clauses.iter().find_map(|c| match &c.atom {
            Atom::Out(_, Some(t)) | Atom::In(_, Some(t)) if t == RECORD => Some(c.col),
            _ => None,
        })
    }

    /// Replace every `@record` with the record `id`.
    pub fn bind(&mut self, id: &str) {
        for clause in &mut self.clauses {
            if let Atom::Out(_, Some(t)) | Atom::In(_, Some(t)) = &mut clause.atom
                && t == RECORD
            {
                id.clone_into(t);
            }
        }
    }
}

/// The atoms that end in a colon.
pub const ATOMS: [&str; 7] = ["is", "kind", "state", "out", "in", "has", "fit"];
/// The words `fit:` takes.
pub const FITS: [&str; 4] = ["fits", "misfit", "untyped", "free"];

fn word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '/' | '-')
}

fn key_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-')
}

struct Scan {
    chars: Vec<char>,
    at: usize,
}

impl Scan {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn done(&self) -> bool {
        self.at >= self.chars.len()
    }

    fn col(&self) -> usize {
        self.at + 1
    }

    fn fault<T>(&self, col: usize, message: impl Into<String>) -> Result<T, Fault> {
        Err(Fault {
            col,
            message: message.into(),
        })
    }

    fn eat(&mut self, c: char) -> bool {
        let found = self.peek() == Some(c);
        if found {
            self.at += 1;
        }
        found
    }

    fn word(&mut self) -> String {
        let from = self.at;
        while self.peek().is_some_and(word_char) {
            self.at += 1;
        }
        self.chars
            .get(from..self.at)
            .unwrap_or_default()
            .iter()
            .collect()
    }

    fn blank(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.at += 1;
        }
    }
}

/// Read an expression.
pub fn parse(text: &str) -> Result<Expr, Fault> {
    let mut scan = Scan {
        chars: text.chars().collect(),
        at: 0,
    };
    scan.blank();
    if scan.done() {
        return scan.fault(
            1,
            "empty expression: write one or more clauses such as is:database",
        );
    }
    let mut clauses = Vec::new();
    while !scan.done() {
        clauses.push(clause(&mut scan)?);
        if let Some(c) = scan.peek().filter(|c| !c.is_whitespace()) {
            let message = format!("unexpected {c:?}: clauses are separated by spaces");
            return scan.fault(scan.col(), message);
        }
        scan.blank();
    }
    Ok(Expr { clauses })
}

fn clause(scan: &mut Scan) -> Result<Clause, Fault> {
    let not = scan.eat('!');
    if scan.done() || scan.peek().is_some_and(char::is_whitespace) {
        return scan.fault(
            scan.col(),
            "`!` needs an atom after it, such as !out:owned-by",
        );
    }
    let start = scan.col();
    let head = scan.word();
    if scan.eat(':') {
        let col = scan.col();
        let atom = atom(scan, &head, start)?;
        return Ok(Clause { not, atom, col });
    }
    let atom = field(scan, &head, start)?;
    Ok(Clause {
        not,
        atom,
        col: start,
    })
}

fn named(scan: &mut Scan, what: &str) -> Result<String, Fault> {
    let col = scan.col();
    let name = scan.word();
    match name.is_empty() {
        true => scan.fault(col, format!("expected {what}")),
        false => Ok(name),
    }
}

fn atom(scan: &mut Scan, head: &str, start: usize) -> Result<Atom, Fault> {
    match head {
        "is" => Ok(Atom::Is(named(scan, "a kind name after `is:`")?)),
        "kind" => Ok(Atom::Kind(named(scan, "a kind name after `kind:`")?)),
        "state" => {
            let mut states = vec![named(scan, "a state after `state:`")?];
            while scan.eat(',') {
                states.push(named(scan, "a state after the comma")?);
            }
            Ok(Atom::State(states))
        }
        "out" | "in" => {
            let rel = named(scan, "a relation name")?;
            let target = match scan.eat('=') {
                true => Some(target(scan)?),
                false => None,
            };
            Ok(match head {
                "out" => Atom::Out(rel, target),
                _ => Atom::In(rel, target),
            })
        }
        "has" => {
            let col = scan.col();
            let key = named(scan, "a field key after `has:`")?;
            key_only(scan, &key, col)?;
            Ok(Atom::Has(key))
        }
        "fit" => {
            let col = scan.col();
            let word = named(scan, "fits, misfit, untyped or free after `fit:`")?;
            match FITS.contains(&word.as_str()) {
                true => Ok(Atom::Fit(word)),
                false => scan.fault(
                    col,
                    format!("`fit:` takes fits, misfit, untyped or free, not {word:?}"),
                ),
            }
        }
        other => {
            let near = suggest(other, &ATOMS);
            let hint = did_you_mean(&near, '`')
                .map(|h| format!("; {h}"))
                .unwrap_or_default();
            let message = format!(
                "unknown atom `{other}:`; the atoms are is:, kind:, state:, out:, in:, has:, fit:{hint}"
            );
            scan.fault(start, message)
        }
    }
}

fn target(scan: &mut Scan) -> Result<String, Fault> {
    let col = scan.col();
    if scan.eat('@') {
        return match named(scan, "`record` after `@`")?.as_str() {
            "record" => Ok(RECORD.to_owned()),
            other => scan.fault(
                col,
                format!("unknown target `@{other}`; the only one is `@record`"),
            ),
        };
    }
    let mut word = named(scan, "a record ID after `=`")?;
    if word == "rel" && scan.eat(':') {
        word = format!("rel:{}", named(scan, "a relationship name after `rel:`")?);
    }
    Ok(word)
}

fn key_only(scan: &Scan, key: &str, col: usize) -> Result<(), Fault> {
    match key.chars().all(key_char) {
        true => Ok(()),
        false => scan.fault(
            col,
            format!("{key:?} is not a field key: a key is letters, digits, `_` and `-`"),
        ),
    }
}

fn op(scan: &mut Scan) -> Option<Op> {
    let first = scan.peek()?;
    let second = scan.chars.get(scan.at + 1).copied();
    let (found, width) = match (first, second) {
        ('<', Some('=')) => (Op::Le, 2),
        ('>', Some('=')) => (Op::Ge, 2),
        ('<', _) => (Op::Lt, 1),
        ('>', _) => (Op::Gt, 1),
        ('=', _) => (Op::Eq, 1),
        _ => return None,
    };
    scan.at += width;
    Some(found)
}

fn field(scan: &mut Scan, key: &str, start: usize) -> Result<Atom, Fault> {
    if key.is_empty() {
        let c = scan.peek().unwrap_or(' ');
        let message = format!(
            "unexpected {c:?}: a clause is an atom such as is:database or a comparison such as latency_ms<=250"
        );
        return scan.fault(start, message);
    }
    key_only(scan, key, start)?;
    let Some(op) = op(scan) else {
        let hint = match ATOMS.contains(&key) {
            true => format!("; did you mean `{key}:`?"),
            false => String::new(),
        };
        let message = format!("expected an operator (=, <=, >=, <, >) after {key:?}{hint}");
        return scan.fault(scan.col(), message);
    };
    let col = scan.col();
    let literal = literal(scan)?;
    if op != Op::Eq && !matches!(literal, Literal::Int(_)) {
        return scan.fault(
            col,
            "this operator compares integers; a text value takes only `=`",
        );
    }
    Ok(Atom::Field(key.to_owned(), op, literal))
}

fn literal(scan: &mut Scan) -> Result<Literal, Fault> {
    let col = scan.col();
    if scan.eat('"') {
        let from = scan.at;
        while scan.peek().is_some_and(|c| c != '"') {
            scan.at += 1;
        }
        if scan.done() {
            return scan.fault(col, "this quoted value is never closed");
        }
        let text: String = (scan.chars.get(from..scan.at).unwrap_or_default().iter()).collect();
        scan.at += 1;
        return Ok(Literal::Text(text));
    }
    let word = named(scan, "a value after the operator")?;
    let digits = word.strip_prefix('-').unwrap_or(&word);
    if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
        return match word.parse::<i64>() {
            Ok(n) => Ok(Literal::Int(n)),
            Err(error) => scan.fault(
                col,
                format!("{word} is out of range for an integer: {error}"),
            ),
        };
    }
    Ok(Literal::Text(word))
}

#[cfg(test)]
#[path = "expr_tests.rs"]
mod tests;
