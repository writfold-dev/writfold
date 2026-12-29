//! A revision is a separate create-new record, not a replacement template.
//! Its name binds the proposal, so two children both survive a Git union.
use super::fold::Graph;
use crate::catalog::source::duplicate_key;
use crate::gate::receipt::canonical;
use crate::write::atomic::digest;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;
use writfold_core::{reroute, route};

#[cfg(test)]
mod tests;

const SCHEMA: &str = "writfold-plan-revision/1";

/// What the caller saw and what to check again under the lock. The local
/// repository location is never part of a shared revision or its parent.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Proposal {
    pub parent: String,
    pub steps: Vec<String>,
    pub repo: Option<(PathBuf, String)>,
}

/// A recorded decision. `policy` is the length of the pin prefix in force.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Revision {
    pub previous: Option<String>,
    pub parent: String,
    pub policy: usize,
    pub steps: Vec<String>,
    pub reason: String,
    pub by: String,
    pub recorded: String,
    pub digest: String,
    pub author: Option<crate::author::Stamp>,
}

impl Revision {
    fn body(&self, run: &str) -> Value {
        let mut value = json!({
            "schema": SCHEMA, "run": run, "previous": self.previous,
            "parent": self.parent, "policy": self.policy, "steps": self.steps,
            "reason": self.reason, "by": self.by, "recorded": self.recorded,
        });
        if let (Some(author), Value::Object(map)) = (&self.author, &mut value) {
            map.insert("author".into(), author.to_json());
        }
        value
    }

    /// Both the filename and the claim come from the very same bytes.
    pub fn encode(&self, run: &str) -> Result<(String, Vec<u8>), String> {
        let mut body = self.body(run);
        let hex = digest(canonical(&body).as_bytes());
        body["digest"] = json!(format!("sha256:{hex}"));
        let mut bytes = serde_json::to_vec_pretty(&body).map_err(|e| e.to_string())?;
        bytes.push(b'\n');
        Ok((format!("revise-{hex}.json"), bytes))
    }
}

/// Closed work must be a prefix, including skips. A done and skip on the
/// same path cannot be reduced to one historical close.
fn ordered(graph: &Graph, prefix: usize) -> bool {
    graph.obstruction.is_none()
        && graph.invalid.is_empty()
        && super::fold::evidence::validate(graph).is_ok()
        && graph
            .steps
            .iter()
            .all(|s| s.done.is_none() || s.skipped.is_none())
        && graph.steps.iter().skip(prefix).all(|s| !s.closed())
        && graph
            .splices
            .iter()
            .enumerate()
            .all(|(i, (_, s, _))| usize::try_from(s.ordinal).ok() == i.checked_add(1))
        && super::disorder::find(graph).count() == 0
}

/// Project a clean flat spine into whole-step references, including all
/// fixed positions. Never discard an unknown or repeated proposal entry.
pub fn propose(
    graph: &Graph,
    parent: &str,
    steps: &[String],
    open: bool,
    same: bool,
) -> Result<Vec<String>, String> {
    let prefix = graph.steps.iter().take_while(|s| s.closed()).count();
    let indices: BTreeMap<_, _> = graph
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| (s.path.as_str(), i))
        .collect();
    let slots: Vec<_> = graph
        .steps
        .iter()
        .map(|s| (s.usage, s.closed() || s.locked))
        .collect();
    let proposed = steps
        .iter()
        .map(|s| indices.get(s.as_str()).copied().unwrap_or(slots.len()));
    let order: Vec<_> = (0..prefix).chain(proposed).collect();
    let basis = reroute::Basis {
        open,
        flat: graph.splices.iter().all(|(_, s, t)| {
            s.parent.is_empty()
                && s.includes.is_empty()
                && t.steps
                    .iter()
                    .all(|step| step.include.is_none() && step.repeat.is_none())
        }),
        clean: indices.len() == slots.len() && ordered(graph, prefix),
        pinned: graph.pinned,
        policy_same: same,
        permutation: route::permutation(&slots, &order),
        changed: order.iter().copied().ne(0..slots.len()),
    };
    let current = graph.parent.as_deref();
    if !reroute::admit(&basis, parent.as_bytes(), current.map(str::as_bytes)) {
        let why = if current != Some(parent) {
            "parent changed or unavailable; read plan status and reconsider the order"
        } else if !open {
            "the run is not open"
        } else if !basis.flat {
            "only flat root templates can be revised, without includes, loops or nested splices"
        } else if !basis.clean {
            "the recorded steps do not form a single ordered plan"
        } else if !basis.pinned || !same {
            "the policy is incomplete or has moved; check plan status"
        } else if !basis.permutation {
            "list each open path once, keeping root boundaries and locked positions"
        } else {
            "the order is unchanged"
        };
        return Err(why.into());
    }
    Ok(graph
        .steps
        .iter()
        .take(prefix)
        .map(|s| s.path.clone())
        .chain(steps.iter().cloned())
        .collect())
}

fn line(text: &str) -> bool {
    !text.is_empty() && text.trim() == text && !text.chars().any(char::is_control)
}

pub(super) fn token(text: &str) -> bool {
    text.strip_prefix("sha256:")
        .is_some_and(|hex| hex.parse::<writfold_domain::ContentDigest>().is_ok())
}

/// Reconstruct all known keys, including explicit null at genesis. Neither
/// a competing spelling of a field nor an extra directive is ignored.
pub fn parse(text: &str, run: &str, name: &str) -> Result<Revision, String> {
    let mut body: Value = serde_json::from_str(text).map_err(|e| format!("not JSON ({e})"))?;
    if let Some(key) = duplicate_key(text) {
        return Err(format!("duplicate key {key:?}"));
    }
    let claimed = body.as_object_mut().and_then(|m| m.remove("digest"));
    let hex = digest(canonical(&body).as_bytes());
    let hash = format!("sha256:{hex}");
    if claimed.as_ref().and_then(Value::as_str) != Some(&hash)
        || name != format!("revise-{hex}.json")
    {
        return Err("digest or file name does not match revision".into());
    }
    let field = |key: &str| {
        body.get(key)
            .and_then(Value::as_str)
            .filter(|v| line(v))
            .map(str::to_owned)
            .ok_or_else(|| format!("invalid {key}"))
    };
    let previous = match body.get("previous") {
        Some(Value::Null) => None,
        _ => Some(field("previous")?),
    };
    let policy = body
        .get("policy")
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or("invalid policy cut")?;
    let steps = body
        .get("steps")
        .and_then(Value::as_array)
        .ok_or("missing steps")?
        .iter()
        .map(|s| {
            s.as_str()
                .filter(|v| line(v))
                .map(str::to_owned)
                .ok_or("invalid step")
        })
        .collect::<Result<Vec<_>, _>>()?;
    let revision = Revision {
        previous,
        parent: field("parent")?,
        policy,
        steps,
        reason: field("reason")?,
        by: field("by")?,
        recorded: field("recorded")?,
        digest: hash,
        author: body
            .get("author")
            .map(|_| crate::author::Stamp::read_json(&body)),
    };
    if !token(&revision.parent)
        || !revision.previous.as_deref().is_none_or(token)
        || crate::time::parse(&revision.recorded)
            .map(crate::time::stamp)
            .as_ref()
            != Some(&revision.recorded)
        || body != revision.body(run)
    {
        return Err("invalid revision fields, schema or run".into());
    }
    Ok(revision)
}
