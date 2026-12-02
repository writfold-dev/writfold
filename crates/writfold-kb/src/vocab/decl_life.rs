//! The reader of a lifecycle (`writfold-lifecycle/1`): its states, the
//! `a -> b` edges it lists, the `past` edges taken only on the record and
//! the states it calls final. Every fault of the file is reported at its
//! position, in the file: an edge that names no state, the same state
//! twice, an edge out of a final state (the kernel would never take it:
//! `value.conflict`, the RFC's `life.final-leaves`). Tested, with a golden
//! diagnostic per fault. A `[needs]` table ([`super::decl_needs`]) is
//! read too, for the verbs that will use it (#285), and an `[invariants]`
//! table ([`super::decl_invariants`], #297).
use super::decl::{key_line, name};
use super::decl_field::tables;
use super::decl_invariants::invariants;
use super::decl_needs::needs;
use super::{Decl, LIFECYCLE_SCHEMA, Lifecycle};
use crate::defs::{Check, Dialect, Field, Spanned, Text};
use crate::gate::def_check::schema;
use writfold_core::diag::{Report, Span};

/// The keys a lifecycle file may have.
pub const KEYS: [&str; 6] = ["schema", "lifecycle", "states", "edges", "past", "final"];

pub(super) fn is_state(word: &str) -> bool {
    !word.is_empty()
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'/'))
}

/// An array of state words, each a word and none twice.
fn states(c: &mut Check<'_>, key: &str, given: &[Spanned<Text>]) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    let mut fine = true;
    for item in given {
        if !is_state(item.str()) {
            let why = format!("{:?} is not a state word", item.str());
            c.error("value.form", Some(item.span), why)
                .label("not a state");
            fine = false;
        } else if out.iter().any(|s| s == item.str()) {
            let why = format!("state {:?} is in `{key}` twice", item.str());
            c.error("value.twice", Some(item.span), why)
                .label("given again");
            fine = false;
        }
        out.push(item.str().to_owned());
    }
    fine.then_some(out)
}

/// The edges of one array, and where each is written.
type Edges = (Vec<(String, String)>, Vec<Span>);

/// The edges of one array, each `a -> b` between two states.
fn edges(c: &mut Check<'_>, key: &str, (states, finals): (&[String], &[String])) -> Option<Edges> {
    let given = match c.list(key) {
        Field::Absent => return Some((Vec::new(), Vec::new())),
        Field::Bad => return None,
        Field::Got(given) => given.value,
    };
    let mut out: Vec<(String, String)> = Vec::new();
    let mut fine = true;
    for item in &given {
        let Some((from, to)) = item.str().split_once("->") else {
            let why = format!("{:?} is not an edge", item.str());
            c.error("value.form", Some(item.span), why)
                .label("not `a -> b`")
                .help("write an edge as \"a -> b\"".into());
            fine = false;
            continue;
        };
        let edge = (from.trim().to_owned(), to.trim().to_owned());
        fine &= edge_faults(c, key, item, &edge, (states, finals));
        if fine && out.contains(&edge) {
            let why = format!("edge {:?} is in `{key}` twice", item.str());
            c.error("value.twice", Some(item.span), why)
                .label("given again");
            fine = false;
        }
        out.push(edge);
    }
    let spans = given.iter().map(|i| i.span).collect();
    fine.then_some((out, spans))
}

/// Whether one edge is between two listed states, two states, and not out
/// of a final one; each fault reported.
fn edge_faults(
    c: &mut Check<'_>,
    key: &str,
    item: &Spanned<Text>,
    (from, to): &(String, String),
    (states, finals): (&[String], &[String]),
) -> bool {
    let mut fine = true;
    for word in [from, to] {
        if !states.contains(word) {
            let why = format!(
                "edge {:?} names {word:?}, which is not in `states`",
                item.str()
            );
            c.error("ref.undefined", Some(item.span), why)
                .label("names no state");
            fine = false;
        }
    }
    if from == to {
        let why = format!("edge {:?} names the same state twice", item.str());
        c.error("value.form", Some(item.span), why)
            .label("a change to the state a record has is not a change");
        fine = false;
    } else if finals.contains(from) {
        let why = format!(
            "{key} edge {:?} leaves {from:?}, which is final",
            item.str()
        );
        c.error("value.conflict", Some(item.span), why)
            .label("out of a final state")
            .help(format!(
                "nothing leaves a final state: remove the edge, or take {from:?} out of `final`"
            ));
        fine = false;
    }
    fine
}

/// The `final` states: each one of `states`.
fn finals(c: &mut Check<'_>, states: &[String]) -> Option<(Vec<String>, Vec<Span>)> {
    let given = match c.list("final") {
        Field::Absent => return Some((Vec::new(), Vec::new())),
        Field::Bad => return None,
        Field::Got(given) => given.value,
    };
    let mut fine = true;
    for (n, item) in given.iter().enumerate() {
        if !states.iter().any(|s| s == item.str()) {
            let why = format!("final state {:?} is not in `states`", item.str());
            c.error("ref.undefined", Some(item.span), why)
                .label("names no state");
            fine = false;
        } else if given[..n].iter().any(|e| e.str() == item.str()) {
            let why = format!("state {:?} is in `final` twice", item.str());
            c.error("value.twice", Some(item.span), why)
                .label("already listed")
                .help("list each final state once".into());
            fine = false;
        }
    }
    let names = given.iter().map(|i| i.str().to_owned()).collect();
    fine.then(|| (names, given.iter().map(|i| i.span).collect()))
}

/// Every fault of one lifecycle declaration, or the declaration.
pub fn lifecycle(text: &str, stem: &str, shown: &str) -> Result<Lifecycle, Report> {
    let what = "a lifecycle declaration";
    let mut c = Check::read_in(shown, text, what, Dialect::Tables);
    c.unknown_keys(&KEYS, &KEYS, "not a lifecycle key");
    let known = tables(
        &mut c,
        &[("needs", 1, "[needs]"), ("invariants", 1, "[invariants]")],
    );
    schema(&mut c, LIFECYCLE_SCHEMA);
    let name = name(&mut c, "lifecycle", stem);
    let given = c.need_list(
        "states",
        "a lifecycle",
        "states = [\"active\", \"retired\"]",
    );
    let states_at: Vec<Span> = given.iter().flatten().map(|i| i.span).collect();
    let states = given.and_then(|g| states(&mut c, "states", &g));
    if c.doc.get("edges").is_none() {
        c.missing("edges", "a lifecycle", "edges = [\"active -> retired\"]");
    }
    let finals = states.as_deref().and_then(|s| finals(&mut c, s));
    let table = states
        .as_deref()
        .zip(finals.as_ref().map(|f| f.0.as_slice()));
    let listed = table.and_then(|t| edges(&mut c, "edges", t));
    let past = table.and_then(|t| edges(&mut c, "past", t));
    let needs = needs(&mut c);
    let invariants = invariants(&mut c);
    let at = Decl {
        path: shown.to_owned(),
        line: key_line(&c, "lifecycle"),
    };
    let built = (|| {
        known.then_some(())?;
        let (edges, edges_at) = listed?;
        let (past, past_at) = past?;
        let (finals, finals_at) = finals?;
        Some(Lifecycle {
            name: name?,
            states: states?,
            states_at,
            edges,
            edges_at,
            past,
            past_at,
            finals,
            finals_at,
            needs: needs?,
            invariants: invariants?,
            at,
        })
    })();
    c.finish(built)
}
