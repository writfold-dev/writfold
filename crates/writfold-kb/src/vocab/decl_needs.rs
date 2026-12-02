//! The `[needs]` table of a lifecycle (#285): each key is an edge, quoted
//! (`"deprecated -> retired" = ["gate:decommission"]`), each value the
//! words that must hold before that change. Here: the key has the form
//! `a -> b`, the value is an array of strings, no edge is written twice.
//! That the edge is one of the lifecycle's is [`super::sema_life`]'s.
use super::Need;
use crate::defs::{Check, Field, Spanned};

/// The `[needs]` entries, in file order; `Some(empty)` without the table,
/// `None` when one has a fault.
pub(super) fn needs(c: &mut Check<'_>) -> Option<Vec<Need>> {
    let Some(at) = c
        .doc
        .tables
        .iter()
        .position(|t| t.path.len() == 1 && t.path.first().is_some_and(|p| p.value == "needs"))
    else {
        return Some(Vec::new());
    };
    c.within(at, "[needs]", entries).flatten()
}

fn entries(c: &mut Check<'_>) -> Option<Vec<Need>> {
    let keys: Vec<Spanned<String>> = c.doc.entries.iter().map(|e| e.key.clone()).collect();
    let mut out: Vec<Need> = Vec::new();
    let mut fine = true;
    for key in keys {
        let Some((from, to)) = key.value.split_once("->") else {
            let why = format!("{:?} is not an edge", key.value);
            c.error("value.form", Some(key.span), why)
                .label("not `a -> b`")
                .help("write the key as an edge, quoted: \"a -> b\"".into());
            fine = false;
            continue;
        };
        let edge = (from.trim().to_owned(), to.trim().to_owned());
        let gates = match c.list(&key.value) {
            Field::Got(list) => list.value,
            Field::Absent | Field::Bad => {
                fine = false;
                continue;
            }
        };
        if out.iter().any(|n| n.edge == edge) {
            let why = format!("edge {:?} is in `[needs]` twice", key.value);
            c.error("value.twice", Some(key.span), why)
                .label("given again");
            fine = false;
            continue;
        }
        let gates = gates.iter().map(|g| g.str().to_owned()).collect();
        out.push(Need { edge, key, gates });
    }
    fine.then_some(out)
}
