//! `record link TYPE FROM TO`: one new relationship file, create-new. The
//! types are the built-in ten and the relations a vocabulary declares;
//! `--status` takes the relation's lifecycle states when it names one
//! (#277). The record is judged as a read would judge it and refused
//! unless [`crate::vocab::admit`] admits it: an end whose kind the relation
//! does not list, or that cannot be told, writes nothing.
use super::json::{Json, object};
use super::record::{LINK_STATES, assets, choose, fresh_id};
use super::{Op, Plan, is_slug};
use crate::error::{KbError, Result};
use crate::session::Session;
use crate::vocab::{admit, counted};

#[derive(Clone, Debug, Default)]
pub struct Link {
    pub rel: String,
    pub from: String,
    pub to: String,
    pub status: Option<String>,
    pub evidence: Vec<String>,
    pub applicability: Option<String>,
}

/// `ev:<home>/<slug>`, or a code locator `<repo>@<7-40 hex>:<path>[:a[-b]]`.
fn evidence_ok(item: &str) -> bool {
    if let Some(rest) = item.strip_prefix("ev:") {
        return rest
            .split_once('/')
            .is_some_and(|(h, s)| !h.is_empty() && is_slug(s));
    }
    let Some((repo, rest)) = item.split_once('@') else {
        return false;
    };
    let Some((rev, path)) = rest.split_once(':') else {
        return false;
    };
    let hex = (7..=40).contains(&rev.len()) && rev.bytes().all(|b| b.is_ascii_hexdigit());
    let path = match path.rsplit_once(':') {
        Some((p, range)) if range.bytes().next().is_some_and(|b| b.is_ascii_digit()) => {
            let (a, b) = range.split_once('-').unwrap_or((range, range));
            match (a.parse::<u32>(), b.parse::<u32>()) {
                (Ok(a), Ok(b)) if a >= 1 && a <= b => p,
                _ => return false,
            }
        }
        _ => path,
    };
    !repo.is_empty() && hex && !path.is_empty()
}

/// The type and the state word, from the built-in lists or the
/// relation's declaration.
fn words(session: &Session<'_>, l: &Link) -> Result<(String, String)> {
    let types = admit::link_types(session);
    let types: Vec<&str> = types.iter().map(String::as_str).collect();
    // When a vocabulary file did not read, an unlisted relation name may live
    // in that file; hand it to `admit::admit` so law V refuses (exit 3) on doubt.
    let rel = if !types.contains(&l.rel.as_str())
        && !l.rel.trim().is_empty()
        && session.vocabulary().is_some_and(|v| !v.relations.whole())
    {
        l.rel.trim().to_owned()
    } else {
        choose("type", Some(l.rel.as_str()), "", &types)?
    };
    let states = admit::link_states(session, &rel);
    let (allowed, default): (Vec<&str>, &str) = match &states {
        Some(own) => (
            own.iter().map(String::as_str).collect(),
            own.first().map_or("explicit", String::as_str),
        ),
        None => (LINK_STATES.to_vec(), "explicit"),
    };
    let status = choose("--status", l.status.as_deref(), default, &allowed)?;
    Ok((rel, status))
}

pub fn link(session: &Session<'_>, l: &Link) -> Result<Plan> {
    let (rel, status) = words(session, l)?;
    assets(session, &[l.from.clone(), l.to.clone()])?;
    if let Some(bad) = l.evidence.iter().find(|e| !evidence_ok(e)) {
        return Err(KbError::Usage(format!(
            "evidence {bad:?} is neither ev:<home>/<slug> nor <repo>@<commit>:<path>[:a-b]"
        )));
    }
    // Canonical relationship filename (<type>__<from>__<to>.json, #1757).
    let filename = writfold_records::layout::canonical_link_filename(&rel, &l.from, &l.to)
        .ok_or_else(|| KbError::Usage("type, from and to must be non-empty".into()))?;
    let stem = filename
        .strip_suffix(".json")
        .unwrap_or(&filename)
        .to_owned();
    fresh_id(session, &format!("rel:{stem}"))?;
    let applicability = l
        .applicability
        .as_deref()
        .map(str::trim)
        .unwrap_or_default();
    let author = crate::author::Stamp::for_workspace(session.ws);
    let mut fields = vec![
        ("schema_version", Json::Int(1)),
        ("id", Json::Text(stem.clone())),
        ("type", Json::Text(rel.clone())),
        ("from", Json::Text(l.from.clone())),
        ("to", Json::Text(l.to.clone())),
        ("status", Json::Text(status.clone())),
        ("evidence", Json::List(l.evidence.clone())),
        ("applicability", Json::Text(applicability.to_owned())),
    ];
    if author.witness != writfold_core::author::Witness::None {
        fields.push(("author", Json::Text(author.format_line())));
    }
    let bytes = object(&fields);
    admit::admit(
        session,
        &admit::pending(
            "relationship",
            &format!("rel:{stem}"),
            Some(&status),
            &bytes,
        ),
    )?;
    if let Some(why) = counted::refusal(session, &rel, (&l.from, &l.to), &status) {
        return Err(KbError::Refused(why));
    }
    if let Some(why) = crate::vocab::acyclic::refusal(session, &rel, (&l.from, &l.to), &status) {
        return Err(KbError::Refused(why));
    }
    Ok(Plan {
        ops: vec![Op::Create {
            path: format!("inventory/relationships/{filename}"),
            bytes: bytes.into_bytes(),
        }],
        show: Some(format!("rel:{stem}")),
        notes: Vec::new(),
        current: None,
        verb: "record-link",
        args: vec![stem],
    })
}

#[cfg(test)]
mod tests {
    use super::evidence_ok;

    #[test]
    fn evidence_forms() {
        assert!(evidence_ok("ev:harbor/fsync-latency"));
        assert!(evidence_ok("demo@abcdef1:src/a.rs:3-5"));
        assert!(evidence_ok("demo@abcdef1:src/a.rs"));
        assert!(!evidence_ok("demo@main:src/a.rs"));
        assert!(!evidence_ok("demo@abcdef1:src/a.rs:5-3"));
        assert!(!evidence_ok("ev:harbor/Bad"));
    }
}
