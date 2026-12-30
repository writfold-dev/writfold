//! The `[invariants]` table of a lifecycle (#297): what a team says must
//! hold of the lifecycle's written changes. Three keys, each an array of
//! strings, each string one invariant:
//!
//! - `never = ["a -> b"]`: no sequence of changes leads from `a` to `b`;
//! - `reaches_final = ["a"]` (`"*"` for every state): a final state can be
//!   reached from the state;
//! - `through = ["a -> b via z"]`: every sequence from `a` to `b` visits
//!   `z`.
//!
//! Here: each string has its form, the two ends are two states, none is
//! written twice. That the states are the lifecycle's, and whether the
//! invariant holds, is [`super::sema_invariant`]'s (`Calculus.Invariant`,
//! decided by `writfold_core::invariant`). Tested.
use super::decl_life::is_state;
use crate::defs::{Check, Field, Spanned, Text};
use writfold_sources::diag::Span;

/// The keys of the table.
pub const KEYS: [&str; 3] = ["never", "reaches_final", "through"];

/// What one invariant says.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Form {
    /// No path from the first state to the second.
    Never(String, String),
    /// A final state can be reached from the state; `None` is every state.
    ReachesFinal(Option<String>),
    /// Every path from the first state to the second visits the third.
    Through(String, String, String),
}

/// One invariant and where it is written.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Invariant {
    pub form: Form,
    pub span: Span,
}

impl Form {
    /// The invariant as a team writes it, for messages.
    pub fn shown(&self) -> String {
        match self {
            Form::Never(a, b) => format!("never \"{a} -> {b}\""),
            Form::ReachesFinal(Some(a)) => format!("reaches_final \"{a}\""),
            Form::ReachesFinal(None) => "reaches_final \"*\"".to_owned(),
            Form::Through(a, b, z) => format!("through \"{a} -> {b}\" via \"{z}\""),
        }
    }

    /// The states it names.
    pub fn states(&self) -> Vec<&str> {
        match self {
            Form::Never(a, b) => vec![a, b],
            Form::ReachesFinal(a) => a.iter().map(String::as_str).collect(),
            Form::Through(a, b, z) => vec![a, b, z],
        }
    }
}

/// The `[invariants]` entries, in file order; `Some(empty)` without the
/// table, `None` when one has a fault.
pub(super) fn invariants(c: &mut Check<'_>) -> Option<Vec<Invariant>> {
    let at =
        c.doc.tables.iter().position(|t| {
            t.path.len() == 1 && t.path.first().is_some_and(|p| p.value == "invariants")
        });
    let Some(at) = at else {
        return Some(Vec::new());
    };
    c.within(at, "[invariants]", entries).flatten()
}

fn entries(c: &mut Check<'_>) -> Option<Vec<Invariant>> {
    c.unknown_keys(&KEYS, &KEYS, "not an invariant form");
    let mut out: Vec<Invariant> = Vec::new();
    let mut fine = true;
    for key in KEYS {
        let items = match c.list(key) {
            Field::Absent => continue,
            Field::Bad => {
                fine = false;
                continue;
            }
            Field::Got(list) => list.value,
        };
        for item in &items {
            match parse(c, key, item) {
                Some(form) if out.iter().any(|i| i.form == form) => {
                    let why = format!("invariant {} is in `[invariants]` twice", form.shown());
                    c.error("value.twice", Some(item.span), why)
                        .label("given again");
                    fine = false;
                }
                Some(form) => out.push(Invariant {
                    form,
                    span: item.span,
                }),
                None => fine = false,
            }
        }
    }
    out.sort_by_key(|i| i.span.start);
    fine.then_some(out)
}

fn fault<T>(c: &mut Check<'_>, item: &Spanned<Text>, what: &str, help: &str) -> Option<T> {
    let why = format!("{:?} is not {what}", item.str());
    c.error("value.form", Some(item.span), why)
        .label("not an invariant")
        .help(help.to_owned());
    None
}

fn parse(c: &mut Check<'_>, key: &str, item: &Spanned<Text>) -> Option<Form> {
    let text = item.str().trim();
    match key {
        "reaches_final" if text == "*" => Some(Form::ReachesFinal(None)),
        "reaches_final" if is_state(text) => Some(Form::ReachesFinal(Some(text.to_owned()))),
        "reaches_final" => fault(
            c,
            item,
            "a state",
            "write a state word, or \"*\" for every state",
        ),
        "never" => {
            let (a, b, _) = ends(c, item, text, false)?;
            Some(Form::Never(a, b))
        }
        _ => {
            let (a, b, z) = ends(c, item, text, true)?;
            Some(Form::Through(a, b, z))
        }
    }
}

/// `a -> b`, and for `through` `a -> b via z`: the states, the two ends
/// not the same.
fn ends(
    c: &mut Check<'_>,
    item: &Spanned<Text>,
    text: &str,
    via: bool,
) -> Option<(String, String, String)> {
    let (want, help) = if via {
        (
            "an invariant `a -> b via z`",
            "write the invariant as \"a -> b via z\"",
        )
    } else {
        ("an edge `a -> b`", "write the invariant as \"a -> b\"")
    };
    let Some((from, rest)) = text.split_once("->") else {
        return fault(c, item, want, help);
    };
    let words: Vec<&str> = rest.split_whitespace().collect();
    let (to, z) = match (via, words.as_slice()) {
        (false, [to]) => (*to, ""),
        (true, [to, "via", z]) => (*to, *z),
        _ => return fault(c, item, want, help),
    };
    let from = from.trim();
    if !(is_state(from) && is_state(to) && (!via || is_state(z))) {
        let help = "a state is letters, digits, `_`, `-`, `.` and `/`";
        return fault(c, item, want, help);
    }
    if from == to {
        let why = format!("{:?} names the same state at both ends", item.str());
        c.error("value.form", Some(item.span), why)
            .label("a state is on its own path")
            .help("name two different states".into());
        return None;
    }
    Some((from.to_owned(), to.to_owned(), z.to_owned()))
}
