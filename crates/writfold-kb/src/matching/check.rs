//! A name in a `--where` expression must be one a declaration speaks of,
//! and a name that is not is refused before any query runs, with the
//! column it was written at and the nearest declared names. A directory
//! that did not list in full cannot say a name is absent, so it is not
//! refused then. Tested.
use super::expr::{Atom, Expr, Fault};
use crate::vocab::LINK_TYPES;
use crate::vocab::Vocabulary;
use crate::vocab::names::Found;
use writfold_sources::diag::suggest::{did_you_mean, listed, suggest};

fn refuse<T>(col: usize, message: String) -> Result<T, Fault> {
    Err(Fault { col, message })
}

/// The refusal for a name nothing declares: the declared ones, and the
/// nearest.
fn unknown<T>(col: usize, (what, name): (&str, &str), known: &[&str]) -> Result<T, Fault> {
    let mut out = format!("{what} {name:?} is not declared");
    if let Some(all) = listed(known) {
        out.push_str(&format!(" (declared: {all})"));
    }
    if let Some(near) = did_you_mean(&suggest(name, known), '`') {
        out.push_str(&format!("; {near}"));
    }
    refuse(col, out)
}

fn need<'v>(v: Option<&'v Vocabulary>, col: usize, what: &str) -> Result<&'v Vocabulary, Fault> {
    match v {
        Some(v) => Ok(v),
        None => refuse(
            col,
            format!(
                "this KB declares no vocabulary (.writfold/vocabulary/), so no {what} is declared"
            ),
        ),
    }
}

fn kind(v: &Vocabulary, col: usize, name: &str) -> Result<(), Fault> {
    match v.kinds.find("", name) {
        Found::One(_) | Found::Unlisted => Ok(()),
        Found::Many(_) => refuse(
            col,
            format!("kind {name:?} is ambiguous: write its full name"),
        ),
        Found::Missing if v.kinds.unlisted.is_some() => Ok(()),
        Found::Missing => {
            let names: Vec<String> = v.kinds.files.iter().map(|f| f.qname()).collect();
            let known: Vec<&str> = names.iter().map(String::as_str).collect();
            unknown(col, ("kind", name), &known)
        }
    }
}

fn relation(v: Option<&Vocabulary>, col: usize, name: &str) -> Result<(), Fault> {
    let mut names: Vec<String> = LINK_TYPES.iter().map(|t| (*t).to_owned()).collect();
    if let Some(v) = v {
        match v.relations.find("", name) {
            Found::One(_) | Found::Many(_) | Found::Unlisted => return Ok(()),
            Found::Missing if v.relations.unlisted.is_some() => return Ok(()),
            Found::Missing => names.extend(v.relations.files.iter().map(|f| f.qname())),
        }
    }
    if names.iter().any(|n| n == name) {
        return Ok(());
    }
    let known: Vec<&str> = names.iter().map(String::as_str).collect();
    unknown(col, ("relation", name), &known)
}

/// The keys a kind declares (`[field.*]` and `required`), over every
/// kind that read.
fn keys(v: &Vocabulary) -> Vec<&str> {
    let mut keys: Vec<&str> = Vec::new();
    for k in v.kinds.read() {
        keys.extend(k.fields.iter().map(|f| f.key.value.as_str()));
        keys.extend(k.required.iter().map(String::as_str));
    }
    keys.sort_unstable();
    keys.dedup();
    keys
}

fn field(v: &Vocabulary, col: usize, key: &str) -> Result<(), Fault> {
    let known = keys(v);
    match known.contains(&key) || !v.kinds.whole() {
        true => Ok(()),
        false => unknown(col, ("field", key), &known),
    }
}

/// Refuse the first name that is not declared.
pub fn validate(expr: &Expr, v: Option<&Vocabulary>) -> Result<(), Fault> {
    for clause in &expr.clauses {
        let col = clause.col;
        match &clause.atom {
            Atom::Is(name) | Atom::Kind(name) => kind(need(v, col, "kind")?, col, name)?,
            Atom::Out(rel, _) | Atom::In(rel, _) => relation(v, col, rel)?,
            Atom::Has(key) | Atom::Field(key, _, _) => field(need(v, col, "field")?, col, key)?,
            Atom::Fit(_) => {
                need(v, col, "fit")?;
            }
            Atom::State(_) => {}
        }
    }
    Ok(())
}
