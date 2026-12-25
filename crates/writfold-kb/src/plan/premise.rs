//! Premise pins (#257, `docs/rfcs/2026-12-02-premise-pins.md`): a step
//! declares the KB records it relies on (`premise=<ID>` in its template
//! string), `plan advance` records the revision of each with the done
//! event, and a done step whose premise moved or no longer resolves reads
//! `!stale`, naming the record. The step stays done.
//!
//! A record is resolved by its ID in the index (`claims`: one file claims
//! it, or it is missing or ambiguous); its revision is the Git blob ID of
//! that file's bytes in the work tree. Resolving and hashing are IO and
//! tested here; what a comparison means is [`writfold_core::pin::revision`]
//! and whether a step is stale is [`writfold_core::plan::premise::stale`].
//! Retrieval is not a premise: nothing but a template's declaration is
//! ever recorded.
use super::adoption::Adoption;
use super::fold::{Graph, Step};
use crate::emit::{More, Row};
use crate::error::{KbError, Result};
use crate::session::Session;
use crate::workspace::{CANCELLED, budgets};
use serde_json::{Map, Value, json};
use writfold_core::pin::Pin;
use writfold_runtime::git::gate_hash_paths;
use writfold_runtime::git::start::Programs;

/// The word a template writes before a record ID.
pub const PREFIX: &str = "premise=";

/// A premise as a done event records it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Recorded {
    pub record: String,
    /// The KB-relative file that held it, for display.
    pub path: String,
    /// The Git blob ID of that file's bytes.
    pub blob: String,
}

/// What a premise's ID resolves to now.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Now {
    At {
        path: String,
        blob: String,
    },
    Missing,
    /// This many files claim the ID.
    Ambiguous(usize),
    Unreadable,
}

/// A recorded premise judged against the present.
#[derive(Clone, Debug)]
pub struct JudgedPremise {
    pub recorded: Recorded,
    pub now: Now,
    /// The pin the step reads by: against the adopted revision when an
    /// adoption is in force (#327), else against the recorded one.
    pub pin: Pin,
    /// The adoption in force, if any.
    pub adoption: Option<super::adoption::Adoption>,
}

/// An ID the index could hold: printable, no space, not empty.
pub fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':'))
}

/// The done event's value with `premises` added, only when there are any.
pub fn with(mut value: Value, premises: &[Recorded]) -> Value {
    if let (false, Value::Object(map)) = (premises.is_empty(), &mut value) {
        map.insert(
            "premises".into(),
            Value::Array(premises.iter().map(one).collect()),
        );
    }
    value
}

fn one(p: &Recorded) -> Value {
    let mut item = Map::new();
    item.insert("record".into(), json!(p.record));
    item.insert("path".into(), json!(p.path));
    item.insert("blob".into(), json!(p.blob));
    Value::Object(item)
}

/// The `premises` of a done event: absent, or a non-empty list.
pub fn parse(v: &Value) -> std::result::Result<Vec<Recorded>, String> {
    let field = |i: &Value, key: &str| {
        (i.get(key).and_then(Value::as_str))
            .filter(|t| !t.is_empty() && !t.contains(['\n', '\r']))
            .map(str::to_owned)
            .ok_or_else(|| format!("premises: {key} is missing or not a one-line string"))
    };
    let item = |i: &Value| {
        Ok(Recorded {
            record: field(i, "record")?,
            path: field(i, "path")?,
            blob: field(i, "blob")?,
        })
    };
    match v.get("premises") {
        None => Ok(Vec::new()),
        Some(Value::Array(items)) if !items.is_empty() => items.iter().map(item).collect(),
        Some(_) => Err("premises is not a non-empty list".into()),
    }
}

/// The files that claim `id` in the index, in path order.
fn claimants(session: &Session<'_>, id: &str) -> Option<Vec<String>> {
    let mut stmt = (session.conn)
        .prepare_cached("SELECT path FROM claims WHERE id = ?1 ORDER BY path")
        .ok()?;
    let rows = stmt.query_map([id], |r| r.get::<_, String>(0)).ok()?;
    rows.collect::<std::result::Result<Vec<_>, _>>().ok()
}

/// The blob ID of each KB-relative file in the work tree; `None` for one
/// that is not a file, or when Git cannot hash them.
pub(crate) fn blobs(session: &Session<'_>, paths: &[String]) -> Vec<Option<String>> {
    let mut out = vec![None; paths.len()];
    let (Some(git), Some(repo)) = (&session.git, &session.ws.repo) else {
        return out;
    };
    // --stdin-paths cannot represent a line break. Keep that one file
    // unreadable without losing the other pins in the same batch (#377).
    let here: Vec<usize> = (0..paths.len())
        .filter(|i| !paths[*i].contains('\n') && session.ws.root.join(&paths[*i]).is_file())
        .collect();
    let named: Vec<String> = here
        .iter()
        .map(|i| format!("{}{}", repo.prefix, paths[*i]))
        .collect();
    let Ok(budgets) = budgets() else {
        return out;
    };
    let hashed = gate_hash_paths(
        git,
        &repo.git_dir,
        &repo.work_tree,
        Programs::Off,
        &named,
        budgets,
        &CANCELLED,
    );
    if let Ok(ids) = hashed {
        for (i, id) in here.into_iter().zip(ids) {
            out[i] = Some(id);
        }
    }
    out
}

/// What each ID resolves to now.
pub fn present(session: &Session<'_>, ids: &[&str]) -> Vec<Now> {
    let found: Vec<Option<Vec<String>>> = ids.iter().map(|id| claimants(session, id)).collect();
    let single: Vec<String> = (found.iter().flatten())
        .filter(|f| f.len() == 1)
        .map(|f| f[0].clone())
        .collect();
    let mut hashed = blobs(session, &single).into_iter();
    let resolve =
        |f: &Option<Vec<String>>, hashed: &mut dyn Iterator<Item = Option<String>>| match f
            .as_deref()
        {
            None => Now::Unreadable,
            Some([]) => Now::Missing,
            Some([path]) => match hashed.next().flatten() {
                Some(blob) => Now::At {
                    path: path.clone(),
                    blob,
                },
                None => Now::Unreadable,
            },
            Some(many) => Now::Ambiguous(many.len()),
        };
    found.iter().map(|f| resolve(f, &mut hashed)).collect()
}

/// Why a premise does not resolve: `missing`, `ambiguous`, `unreadable`.
fn unresolved(now: &Now) -> &'static str {
    match now {
        Now::Missing => "missing",
        Now::Ambiguous(_) => "ambiguous",
        Now::At { .. } | Now::Unreadable => "unreadable",
    }
}

/// `missing: no record answers this ID`: why a premise does not resolve,
/// for a refusal.
pub fn why(now: &Now) -> String {
    let detail = match now {
        Now::Missing => "no record answers this ID".to_owned(),
        Now::Ambiguous(n) => format!("{n} files claim this ID"),
        Now::At { .. } | Now::Unreadable => "its file cannot be read".to_owned(),
    };
    format!("{}: {detail}", unresolved(now))
}

/// The revisions `plan advance` records for `step`'s premises, or a
/// refusal naming the first that does not resolve
/// ([`writfold_core::plan::first_owed`]). No premises, nothing recorded.
pub fn record(session: &Session<'_>, step: &Step) -> Result<Vec<Recorded>> {
    if step.premises.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<&str> = step.premises.iter().map(String::as_str).collect();
    let now = present(session, &ids);
    let resolved: Vec<bool> = now.iter().map(|n| matches!(n, Now::At { .. })).collect();
    if let Some(i) = writfold_core::plan::first_owed(&resolved) {
        return Err(KbError::Refused(format!(
            "not advanced: {} relies on {}, which does not resolve here ({}); nothing written",
            step.path,
            ids[i],
            why(&now[i])
        )));
    }
    let recorded = (step.premises.iter().zip(now)).filter_map(|(id, n)| match n {
        Now::At { path, blob } => Some(Recorded {
            record: id.clone(),
            path,
            blob,
        }),
        _ => None,
    });
    Ok(recorded.collect())
}

/// Judge every done step's recorded premises against the present, each
/// under the adoption in force for it, if any (#327,
/// [`writfold_core::plan::adopt::in_force`] and
/// [`writfold_core::plan::adopt::read`]).
pub fn judge(session: &Session<'_>, graph: &mut Graph, adoptions: &[Adoption]) {
    let recorded: Vec<(usize, Recorded)> = (graph.steps.iter().enumerate())
        .flat_map(|(i, s)| {
            (s.done.iter())
                .flat_map(|(_, d)| d.premises.iter())
                .map(move |p| (i, p.clone()))
        })
        .collect();
    if recorded.is_empty() {
        return;
    }
    let ids: Vec<&str> = recorded.iter().map(|(_, p)| p.record.as_str()).collect();
    let now = present(session, &ids);
    let named = super::adopt::named(adoptions);
    for ((i, recorded), now) in recorded.into_iter().zip(now) {
        let blob = match &now {
            Now::At { blob, .. } => Some(blob.as_bytes()),
            _ => None,
        };
        let Some(step) = graph.steps.get_mut(i) else {
            continue;
        };
        let (path, id) = (step.path.as_bytes(), recorded.record.as_bytes());
        let at = writfold_core::plan::adopt::in_force(path, id, &named);
        let adoption = at.and_then(|k| adoptions.get(k));
        let revised = adoption.map(|a| a.to.as_bytes());
        let reading = writfold_core::plan::adopt::read(recorded.blob.as_bytes(), revised, blob);
        let adoption = adoption.filter(|_| reading.adopted).cloned();
        step.premised.push(JudgedPremise {
            recorded,
            now,
            pin: reading.now,
            adoption,
        });
    }
}

/// Whether a done step reads stale: a gate in `met` no longer holds, or a
/// premise does not ([`writfold_core::plan::premise::stale`]). With no
/// premises this is [`writfold_core::plan::round::stale`].
pub fn stale(step: &Step, met: &[bool], superseded: bool) -> bool {
    let node = writfold_core::plan::Node {
        done: step.done.is_some(),
        skipped: step.skipped.is_some(),
    };
    let pins: Vec<Pin> = step.premised.iter().map(|j| j.pin).collect();
    writfold_core::plan::premise::stale(&node, met, superseded, &pins)
}

/// A premise's word: `held`, `moved`, `unresolved: missing`, or (a gate
/// receipt taken before the premise was declared, #326) `not recorded`;
/// under an adoption (#327) `adopted` when it holds, else `adopted, `
/// and the word.
pub fn word(j: &JudgedPremise) -> String {
    if j.recorded.blob.is_empty() {
        return "not recorded".into();
    }
    let word = match j.pin {
        Pin::Held => "held".into(),
        Pin::Moved | Pin::Aged => "moved".into(),
        Pin::Unreadable => format!("unresolved: {}", unresolved(&j.now)),
    };
    match (&j.adoption, j.pin) {
        (None, _) => word,
        (Some(_), Pin::Held) => "adopted".into(),
        (Some(_), _) => format!("adopted, {word}"),
    }
}

/// `premise D-1 [moved], premise C-2 [unresolved: missing]`: the premises
/// of `step` that do not hold.
pub fn unheld(step: &Step) -> Vec<String> {
    (step.premised.iter())
        .filter(|j| j.pin != Pin::Held)
        .map(|j| format!("premise {} [{}]", j.recorded.record, word(j)))
        .collect()
}

pub(super) fn short(blob: &str) -> &str {
    blob.get(..8).unwrap_or(blob)
}

/// One `premise:` line per recorded premise of a done step.
pub fn lines(row: &mut Row, step: &Step) {
    more(row, &step.premised);
}

/// One `premise:` line per judged premise (a done step's, or a gate
/// receipt's, #326).
pub fn more(row: &mut Row, judged: &[JudgedPremise]) {
    for j in judged {
        if let Some(adoption) = &j.adoption {
            row.more.push(super::adopt::line(j, adoption));
            continue;
        }
        let (path, text) = match (&j.now, j.pin) {
            (Now::At { path, blob }, Pin::Moved) => (
                path,
                format!(
                    "{} [moved] recorded {}, now {}",
                    j.recorded.record,
                    short(&j.recorded.blob),
                    short(blob)
                ),
            ),
            (Now::At { path, .. }, _) => (path, format!("{} [{}]", j.recorded.record, word(j))),
            _ => (
                &j.recorded.path,
                format!("{} [{}]", j.recorded.record, word(j)),
            ),
        };
        let here = !path.is_empty();
        row.more.push(More {
            label: "premise",
            text,
            path: here.then(|| path.clone()),
            line: here.then_some(1),
            ..More::default()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{Recorded, is_id, parse, with};
    use serde_json::json;

    #[test]
    fn premises_round_trip_and_are_absent_when_none() {
        let value = json!({"event": "done"});
        assert_eq!(with(value.clone(), &[]), value);
        let p = Recorded {
            record: "HBR-101".into(),
            path: "ktlo/2026/hbr-101.md".into(),
            blob: "3f2a".into(),
        };
        let written = with(value, std::slice::from_ref(&p));
        assert_eq!(parse(&written), Ok(vec![p]));
        assert_eq!(parse(&json!({})), Ok(Vec::new()));
        assert!(parse(&json!({"premises": []})).is_err());
        assert!(parse(&json!({"premises": [{"record": "a", "path": "b"}]})).is_err());
    }

    #[test]
    fn an_id_is_printable_and_has_no_space() {
        for good in ["HBR-101", "decision/2026-01-10-single-writer", "a.b_c:d"] {
            assert!(is_id(good), "{good}");
        }
        for bad in ["", "a b", "a\"b", "é"] {
            assert!(!is_id(bad), "{bad}");
        }
    }
}
