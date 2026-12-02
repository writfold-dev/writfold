//! `kb export --graph`, the relationship records (#330): each a node of
//! its own, typed by the class of its relation, with its type, its ends
//! (the asset IDs it names, as the native end check looks them up), its
//! status as the index reads it, and its evidence. An inventory file that
//! did not read is left over: the graph cannot hold what it said.
//! Tested IO.
use super::names::{Names, a};
use super::nt::{Graph, text};
use super::profile::Entry;
use super::shapes::Kept;
use crate::error::Result;
use crate::index::query::{self, Rec};
use crate::vocab::Vocabulary;
use crate::vocab::names::Found;
use crate::write::record::LINK_TYPES;
use rusqlite::Connection;
use serde_json::Value;

/// One entry for each asset or relationship file that did not read.
pub fn unread(conn: &Connection, out: &mut Vec<Entry>) -> Result<()> {
    let sql = "SELECT path FROM files WHERE parse_status <> 'ok' \
               AND (path GLOB 'inventory/assets/*' OR path GLOB 'inventory/relationships/*') \
               ORDER BY path";
    let mut st = conn.prepare(sql)?;
    let paths = st.query_map([], |r| r.get::<_, String>(0))?;
    for path in paths {
        let path = path?;
        let construct = match path.starts_with("inventory/assets/") {
            true => "asset",
            false => "relationship",
        };
        let entry = Entry::new(&format!("file:{path}"), construct, "").at(&path, 0);
        out.push(entry.left("the file did not read"));
    }
    Ok(())
}

/// The relation a record's type names, qualified, and whether it lists
/// each end (`from`, `to`); or why it cannot be carried.
type Ends = (String, [bool; 2]);

fn relation_of(v: Option<&Vocabulary>, kept: &Kept, ty: &str) -> std::result::Result<Ends, String> {
    let Some(v) = v else {
        return Err("no vocabulary is declared".into());
    };
    match v.relations.find("", ty) {
        Found::One(at) => match v.relations.files.get(at) {
            Some(f) if kept.relations.get(at).copied().unwrap_or(false) => {
                let said = |r: &crate::vocab::Relation| [r.from.is_some(), r.to.is_some()];
                Ok((f.qname(), f.value.as_ref().map_or([false; 2], said)))
            }
            _ => Err(format!("its relation {ty} is not carried")),
        },
        Found::Many(_) => Err(format!("its type {ty} is ambiguous")),
        Found::Missing if LINK_TYPES.contains(&ty) && v.relations.unlisted.is_none() => {
            Ok((ty.to_owned(), [false; 2]))
        }
        Found::Missing => Err(format!(
            "its type {ty} is not declared: no shape targets it"
        )),
    }
}

/// Whether `id` is an asset of this KB, as the native end check looks
/// it up (by ID).
fn is_asset(conn: &Connection, id: &str) -> bool {
    matches!(query::record(conn, id), Ok(Some(r)) if r.kind == "asset")
}

/// One relationship record.
pub fn record(
    (v, kept, conn): (Option<&Vocabulary>, &Kept, &Connection),
    rec: &Rec,
    (n, g): (&Names, &mut Graph),
    out: &mut Vec<Entry>,
) {
    let me = n.record(&rec.id);
    let field = |k: &str| rec.field(k).unwrap_or_default();
    let (ty, from, to) = (field("type"), field("from"), field("to"));
    let mut left = Vec::new();
    let class = match relation_of(v, kept, &ty) {
        Ok((q, ends)) => {
            for ((side, id), listed) in [("from", &from), ("to", &to)].into_iter().zip(ends) {
                if listed && !is_asset(conn, id) {
                    left.push(format!("its {side} {id} is not an asset in this KB"));
                }
            }
            q
        }
        Err(why) => {
            left.push(why);
            ty.clone()
        }
    };
    g.add(&me, &a(), &n.relationship(&class));
    g.add(&me, &n.of_record("type"), &text(&ty));
    g.add(&me, &n.of_record("from"), &n.asset(&from));
    g.add(&me, &n.of_record("to"), &n.asset(&to));
    let status = rec.status.clone().unwrap_or_else(|| "explicit".into());
    g.add(&me, &n.of_record("status"), &text(&status));
    for item in evidence(&rec.extra) {
        g.add(&me, &n.of_record("evidence"), &text(&item));
    }
    let entry = Entry::new(&format!("relationship:{}", rec.id), "relationship", &rec.id)
        .at(&rec.path, rec.line);
    out.push(match left.is_empty() {
        true => entry,
        false => entry.left(left.join("; ")),
    });
}

/// The record's `evidence`: a list of strings, or one, each trimmed.
fn evidence(extra: &str) -> Vec<String> {
    let found = serde_json::from_str::<Value>(extra).ok();
    let items: Vec<Value> = match found.as_ref().and_then(|v| v.get("evidence")) {
        Some(Value::Array(items)) => items.clone(),
        Some(one @ Value::String(_)) => vec![one.clone()],
        _ => Vec::new(),
    };
    let strings = items.iter().filter_map(|i| i.as_str().map(str::trim));
    strings
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}
