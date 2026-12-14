//! `record asset ID --kind K --name TEXT [...]`: one new
//! `inventory/assets/<id>.json`, create-new, in the shape the KB's assets
//! have (#277). With no `--lifecycle` the state is the first state of the
//! lifecycle the kind names, or `active` without one. The record is judged
//! as a read would judge it and written only when
//! [`crate::vocab::admit`] admits it: an undeclared kind, a missing
//! required key and a state outside the list are refused. With no
//! vocabulary every kind is written unless extra fields were requested:
//! those need a checked declaration on this kind's chain (#419).
mod fields;
use super::json::{Json, object};
use super::record::fresh_id;
use super::{Op, Plan, is_slug, one_line};
use crate::error::{KbError, Result};
use crate::index::query::{self, Resolved};
use crate::session::Session;
use crate::vocab::admit;
pub use fields::AssetField;

#[derive(Clone, Debug, Default)]
pub struct Asset {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub owner: Option<String>,
    pub lifecycle: Option<String>,
    pub locator: Option<String>,
    pub projects: Vec<String>,
    pub aliases: Vec<String>,
    pub notes: Option<String>,
    /// Every `--field` occurrence, in argument order until the guard runs.
    pub fields: Vec<AssetField>,
}

/// Unlike `--kind` filters, a field-bearing request names exactly one kind.
pub fn check_field_kind(kind: &str) -> Result<()> {
    if !crate::vocab::names::is_qname(kind) {
        return Err(KbError::Usage(
            "--field needs one root or qualified --kind name".into(),
        ));
    }
    Ok(())
}

fn given(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
}

/// An ID no record already answers to, by its own ID or as an alias.
fn fresh(session: &Session<'_>, id: &str) -> Result<()> {
    fresh_id(session, id)?;
    match query::resolve(&session.conn, id)? {
        Resolved::None => Ok(()),
        Resolved::One(rec) => Err(KbError::Refused(format!(
            "write conflict: {id} is already a name of {} at {}",
            rec.id, rec.path
        ))),
        Resolved::Many(found) => {
            let ids: Vec<&str> = found.iter().map(|r| r.id.as_str()).collect();
            Err(KbError::Refused(format!(
                "write conflict: {id} is already a name of {}",
                ids.join(", ")
            )))
        }
    }
}

fn items(flag: &str, values: &[String]) -> Result<Vec<String>> {
    values.iter().map(|v| one_line(flag, v)).collect()
}

pub fn plan(session: &Session<'_>, a: &Asset) -> Result<Plan> {
    if !is_slug(&a.id) {
        return Err(KbError::Usage(format!(
            "{:?} is not an asset ID (lower case letters, digits and '-')",
            a.id
        )));
    }
    if !a.fields.is_empty() {
        check_field_kind(&a.kind)?;
    }
    let kind = one_line("--kind", &a.kind)?;
    let name = one_line("--name", &a.name)?;
    fresh(session, &a.id)?;
    let state = match given(&a.lifecycle) {
        Some(word) => one_line("--lifecycle", &word)?,
        None => admit::kind_states(session, &kind)
            .and_then(|states| states.first().cloned())
            .unwrap_or_else(|| "active".to_owned()),
    };
    let mut fields = vec![
        ("id", Json::Text(a.id.clone())),
        ("kind", Json::Text(kind)),
        ("name", Json::Text(name)),
    ];
    if !a.aliases.is_empty() {
        fields.push(("aliases", Json::List(items("--aliases", &a.aliases)?)));
    }
    if let Some(owner) = given(&a.owner) {
        fields.push(("owner", Json::Text(one_line("--owner", &owner)?)));
    }
    fields.push(("lifecycle", Json::Text(state.clone())));
    if !a.projects.is_empty() {
        fields.push(("projects", Json::List(items("--projects", &a.projects)?)));
    }
    fields.push(("schema_version", Json::Int(1)));
    if let Some(locator) = given(&a.locator) {
        fields.push(("locator", Json::Text(one_line("--locator", &locator)?)));
    }
    if let Some(notes) = given(&a.notes) {
        fields.push(("notes", Json::Text(notes)));
    }
    if !a.fields.is_empty() {
        fields.extend(fields::checked(session.vocabulary(), &a.kind, &a.fields)?);
    }
    let bytes = object(&fields);
    admit::admit(
        session,
        &admit::pending("asset", &a.id, Some(&state), &bytes),
    )?;
    Ok(Plan {
        ops: vec![Op::Create {
            path: format!("inventory/assets/{}.json", a.id),
            bytes: bytes.into_bytes(),
        }],
        show: Some(a.id.clone()),
        notes: Vec::new(),
        current: None,
        verb: "record-asset",
        args: vec![a.id.clone()],
    })
}
