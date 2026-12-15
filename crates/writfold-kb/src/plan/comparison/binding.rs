//! Bind only the two splices selected by history, in the same immutable KB.
//! A source describes what was cited, even when that citation cannot bind.
mod filing;
mod inputs;
#[cfg(test)]
mod tests;

use super::{Boundary, Query, Source};
use crate::gate::receipt::canonical;
use inputs::Keys;
use serde_json::{Value, json};
use std::path::Path;
use writfold_core::exit_binding::{ExitEvent, ExpectedExit, ReferencePin, bind_exit};
use writfold_core::exits::Observation;
use writfold_core::gate::{Standing, State};
use writfold_domain::ContentDigest;

type Read<T> = Result<T, &'static str>;

pub fn read(root: &Path, q: &Query, pair: [Boundary; 2]) -> [(Source, Option<Observation>); 2] {
    let [prior, current] = &pair;
    let mut keys = Keys::default();
    [
        one(
            root,
            q,
            q.round.saturating_sub(1),
            prior,
            current,
            &mut keys,
        ),
        one(root, q, q.round, current, prior, &mut keys),
    ]
}

fn digest(text: &str) -> bool {
    text.strip_prefix("sha256:")
        .is_some_and(|hex| hex.parse::<ContentDigest>().is_ok())
}

// Keep relative spellings (including a rejected ./ alias) for diagnosis,
// never display a local absolute path, URL or control characters.
fn relative(path: &str) -> bool {
    path.starts_with("runs/") && !path.contains([':', '\\']) && !path.chars().any(char::is_control)
}

// Never choose the first among duplicate items. A shared locator is still
// reportable, but is not a unique witness.
fn common<'a>(items: &'a [Value], field: impl Fn(&'a Value) -> Option<&'a str>) -> Option<&'a str> {
    let (first, rest) = items.split_first()?;
    let value = field(first)?;
    rest.iter()
        .all(|item| field(item) == Some(value))
        .then_some(value)
}

fn one(
    root: &Path,
    q: &Query,
    round: u64,
    at: &Boundary,
    peer: &Boundary,
    keys: &mut Keys,
) -> (Source, Option<Observation>) {
    let mut source = Source {
        round: at.round,
        splice: at.splice.clone().filter(|p| relative(p)),
        evidence: common(&at.until, |item| item["evidence"].as_str())
            .filter(|p| relative(p))
            .map(str::to_owned),
        pin: common(&at.until, |item| item["witness"]["receipt"].as_str())
            .filter(|p| digest(p))
            .map(str::to_owned),
        reason: at.reason,
    };
    let [item] = at.until.as_slice() else {
        source.reason.get_or_insert(if at.until.is_empty() {
            "witness-missing"
        } else {
            "until-ambiguous"
        });
        return (source, None);
    };
    if source.reason.is_some() {
        return (source, None);
    }
    match project(root, q, round, at, peer, item, keys) {
        Ok(observation) => (source, Some(observation)),
        Err(reason) => {
            source.reason = Some(reason);
            (source, None)
        }
    }
}

fn reference(q: &Query, path: &str) -> Vec<u8> {
    canonical(&json!(["exit-reference", q.run, path])).into_bytes()
}

/// Read the peer's *claim*, independent of its receipt or the rest of its
/// witness. Multiple incompatible claims at this path have no single digest.
fn peer_pin(q: &Query, peer: &Boundary, path: &str, keys: &mut Keys) -> Option<ReferencePin> {
    let cited = match peer.until.as_slice() {
        [item] => item["evidence"].as_str()?,
        _ => path,
    };
    let digest = peer
        .until
        .iter()
        .filter(|item| item["evidence"].as_str() == Some(cited))
        .filter_map(|item| item["witness"].get("receipt"))
        .map(|p| p.as_str().filter(|p| digest(p)).map_or(0, |s| keys.key(s)))
        .reduce(|a, b| if a == b { a } else { 0 })?;
    Some(ReferencePin {
        reference: reference(q, cited),
        digest,
    })
}

fn standing(item: &Value) -> Read<Standing> {
    use Standing::Checked;
    use State::{Failed, Open, Satisfied, Stale, Unknown};
    [
        Checked(Open),
        Checked(Satisfied),
        Checked(Failed),
        Checked(Stale),
        Checked(Unknown),
        Standing::Waived,
        Standing::Attested,
    ]
    .into_iter()
    .find(|s| item["standing"].as_str() == Some(s.name()))
    .ok_or("standing-invalid")
}

fn project(
    root: &Path,
    q: &Query,
    round: u64,
    at: &Boundary,
    peer: &Boundary,
    item: &Value,
    keys: &mut Keys,
) -> Read<Observation> {
    let witness = item.get("witness").ok_or("witness-missing")?;
    let path = item["evidence"].as_str().ok_or("reference-invalid")?;
    let field = |name: &str| {
        witness[name]
            .as_str()
            .filter(|s| digest(s))
            .ok_or("witness-invalid")
    };
    let repository = field("repository_key")?;
    let definition = field("definition")?;
    let pin = ReferencePin {
        reference: reference(q, path),
        digest: keys.key(field("receipt")?),
    };
    let other = peer_pin(q, peer, path, keys);
    let scope = &witness["scope"];
    let scope_key = filing::scope_key(scope, keys)?;
    let body = json!(["body", at.body, at.closure]);
    // History has already checked the run, parent and exact reachable body
    // map. The rank comes from the body count, never the splice ordinal.
    let want = ExpectedExit {
        run: keys.key(&q.run),
        parent: keys.key(&q.parent),
        gate: keys.key(&q.gate),
        round,
        closure: keys.key(&canonical(&body)),
        context: canonical(&json!([
            "exit-context",
            q.run,
            q.parent,
            body,
            q.gate,
            repository,
            scope
        ]))
        .into_bytes(),
    };
    let event = ExitEvent {
        event_count: u64::from(at.splice.is_some()),
        until_count: at.until.len() as u64,
        intact: !at.body.is_empty() && !at.closure.is_empty(),
        boundary: ExpectedExit {
            round: at.round,
            gate: keys.key(item["gate"].as_str().ok_or("gate-invalid")?),
            ..want.clone()
        },
        // Only a mechanical command can write this object. Its receipt
        // independently supplies the class, subject and checked outcome.
        mechanical: witness.is_object(),
        standing: standing(item)?,
        pin,
        repository: keys.key(repository),
        scope: scope_key,
        definition: definition.as_bytes().to_vec(),
    };
    let receipt = filing::read(root, q, path, witness, keys)?;
    let reason = if event.pin.digest != receipt.pin.digest {
        "receipt-pin"
    } else if !receipt.retained_intact {
        "retained-invalid"
    } else if receipt.inputs.is_none() {
        "premises-invalid"
    } else {
        "binding-mismatch"
    };
    bind_exit(Some(want), event, receipt, other).ok_or(reason)
}
