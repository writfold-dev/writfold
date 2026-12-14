//! The authored reference is in `refs` even when the graph has no edge.
//! Bind it to the file; neither the index's default status nor a last-wins
//! JSON parse can establish origin.
use super::endpoint::{self, Endpoint};
use crate::catalog::source::duplicate_key;
use crate::emit::More;
use crate::index::query::Rec;
use crate::session::Session;
use crate::verbs::decision_source::{self, Gap};
use rusqlite::Connection;
use serde_json::{Value, json};
use writfold_core::conflict::{self, DisputeOrigin, Finding};
use writfold_core::guard::Fact;

pub(super) struct Relation {
    pub from: String,
    pub to: String,
    path: String,
    line: u32,
    status: Option<Value>,
    written_origin: Option<Value>,
    reference: bool,
    unconditional: bool,
}

fn authored(conn: &Connection, link: &Relation, indexed_line: u32) -> rusqlite::Result<bool> {
    let sql = "SELECT EXISTS (SELECT 1 FROM refs WHERE path = ?1 AND ord = 0
               AND line = ?2 AND src = ?3 AND rel = 'disputes' AND token = ?4
               AND origin = 'authored' AND (?5 IS NULL OR status = ?5) AND cite_ord IS NULL)";
    let status = link.status.as_ref().and_then(Value::as_str);
    conn.prepare_cached(sql)?.query_row(
        (&link.path, indexed_line, &link.from, &link.to, status),
        |row| row.get(0),
    )
}

pub(super) fn read(session: &Session<'_>, path: &str) -> Result<Option<Relation>, &'static str> {
    let claim = Rec {
        id: format!("rel:{}", crate::layout::stem(path)),
        kind: "relationship".into(),
        path: path.to_owned(),
        ..Rec::default()
    };
    let raw = decision_source::read(session, &claim).map_err(|gap| match gap {
        Gap::Limit => "relationship exceeds 4 MiB",
        Gap::Unreadable => "duplicate, changed or unreadable relationship",
    })?;
    let Ok(Value::Object(mut object)) = serde_json::from_str(&raw) else {
        return Err("invalid relationship JSON");
    };
    if duplicate_key(&raw).is_some() {
        return Err("duplicate relationship key");
    }
    // The index trims these words. Route padded forms to their potential
    // sites too, but only exact raw spellings can establish provenance.
    let exact_type = match object.get("type").and_then(Value::as_str) {
        Some(kind) if kind.trim() == "disputes" => kind == "disputes",
        Some(_) => return Ok(None),
        None => return Err("unknown relationship type"),
    };
    let endpoint = |key| {
        object
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let mut link = Relation {
        from: endpoint("from"),
        to: endpoint("to"),
        path: claim.path,
        line: crate::write::json_edit::key_line(&raw, "to").ok_or("unknown relationship line")?,
        status: object.remove("status"),
        written_origin: object.remove("origin"),
        reference: false,
        unconditional: object
            .get("applicability")
            .is_none_or(|v| v.as_str() == Some("")),
    };
    // Check the reference where the indexer put it, but cite the actual
    // top-level member, not a nested key or string matching its spelling.
    let indexed_line = crate::parse::json::line_of(&raw, "to");
    link.reference = exact_type && authored(&session.conn, &link, indexed_line).unwrap_or(false);
    Ok(Some(link))
}

fn written(value: Option<&Value>) -> &str {
    value.map_or("missing", |v| v.as_str().unwrap_or("malformed"))
}

impl Relation {
    fn origin(&self) -> DisputeOrigin {
        match self.status.as_ref().and_then(Value::as_str) {
            Some("explicit" | "confirmed") => DisputeOrigin::Authored,
            Some("inferred") => DisputeOrigin::Inferred,
            Some("retired") => DisputeOrigin::Retired,
            _ => DisputeOrigin::Unknown,
        }
    }

    fn sourced(&self) -> bool {
        self.reference
            && self.from.trim() == self.from
            && self.to.trim() == self.to
            && self
                .written_origin
                .as_ref()
                .is_none_or(|v| v.as_str() == Some("authored"))
    }

    pub fn assess(&self, left: &Endpoint, right: &Endpoint) -> (Finding, Option<&'static str>) {
        let scope = endpoint::scope(left, right, self.unconditional);
        let finding = conflict::resolve(
            self.origin(),
            self.sourced(),
            conflict::live(left.state),
            conflict::live(right.state),
            scope,
        );
        let reason = left.reason.or(right.reason).or_else(|| {
            if self.origin() == DisputeOrigin::Unknown {
                Some("unknown relationship status")
            } else if !self.sourced() {
                Some("missing or inconsistent provenance")
            } else if scope == Fact::Unknown {
                Some("applicability unknown")
            } else {
                None
            }
        });
        (finding, reason)
    }

    pub fn detail(
        &self,
        result: &str,
        outgoing: bool,
        other: &Endpoint,
        why: Option<&str>,
    ) -> More {
        let (direction, id) = if outgoing {
            ("to", &self.to)
        } else {
            ("from", &self.from)
        };
        let name = if id.is_empty() { "unknown" } else { id };
        let blob = other.blob.as_deref().unwrap_or("unknown");
        let status = written(self.status.as_ref());
        let origin = match self.written_origin.as_ref() {
            Some(value) => written(Some(value)),
            None if self.reference => "authored",
            None => "unknown",
        };
        let mut text =
            format!("{result} {direction} {name} blob={blob} origin={origin} status={status}");
        if let Some(reason) = why {
            text.push_str(&format!(" ({reason})"));
        }
        More {
            label: "conflict",
            text,
            status: Some(result.to_owned()),
            path: Some(self.path.clone()),
            line: Some(self.line),
            extra: vec![
                ("from", json!(self.from)),
                ("to", json!(self.to)),
                ("blob", json!(other.blob)),
                ("origin", json!(origin)),
                ("written_status", json!(self.status)),
            ],
            ..More::default()
        }
    }
}
