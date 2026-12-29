//! Read a pair of recorded `again` boundaries in one immutable KB tree.
//! No current subject, plan judgment, checker or live gate definition.
use crate::catalog::source::duplicate_key;
use crate::emit::{Answer, More, Row};
use crate::error::{KbError, Result};
use crate::history::decision_source;
use crate::index::query;
use crate::session::Session;
use serde_json::{Value, json};
use writfold_core::exit_history;
use writfold_core::exits::{Comparison, Delta, compare};

mod binding;
mod history;

/// All coordinates are mandatory. `round` names the newer body start.
#[derive(Clone, Debug)]
pub struct Query {
    pub run: String,
    pub parent: String,
    pub gate: String,
    pub round: u64,
}

impl Query {
    pub fn validate(&self) -> std::result::Result<(), &'static str> {
        let plain = |s: &str| !s.is_empty() && !s.chars().any(char::is_control);
        let component = |s: &str| plain(s) && !s.contains(['/', '\\']) && !matches!(s, "." | "..");
        if self.round < 2
            || !component(&self.run)
            || !component(&self.gate)
            || !self.parent.split('/').all(component)
        {
            return Err("plan compare needs a run ID, loop path, gate ID and round of at least 2");
        }
        Ok(())
    }
}

#[derive(Debug, Default, Clone)]
struct Boundary {
    round: u64,
    splice: Option<String>,
    closure: Vec<(String, String)>,
    body: String,
    until: Vec<Value>,
    reason: Option<&'static str>,
}

#[derive(Debug, Default)]
struct Source {
    round: u64,
    splice: Option<String>,
    evidence: Option<String>,
    pin: Option<String>,
    reason: Option<&'static str>,
}

/// A missing event might leave no hole at the *end* of a list. Check the
/// omitted tree modes, not just names the scratch directory still holds.
fn sources(session: &Session<'_>, q: &Query, omitted: &[String]) -> Result<[Boundary; 2]> {
    let unavailable = |reason| {
        [q.round.saturating_sub(1), q.round].map(|round| Boundary {
            round,
            reason: Some(reason),
            ..Boundary::default()
        })
    };
    let Some(rec) = query::record(&session.conn, &q.run)? else {
        return Ok(unavailable("run-missing"));
    };
    let dir = format!("{}/", crate::runs::dir(&rec));
    let manifest = decision_source::read(session, &rec).ok().filter(|raw| {
        rec.kind == "run"
            && rec.path == format!("{dir}manifest.json")
            && duplicate_key(raw).is_none()
    });
    let Some(raw) = manifest else {
        return Ok(unavailable("run-invalid"));
    };
    let id = serde_json::from_str::<Value>(&raw).ok();
    if id
        .as_ref()
        .and_then(|v| v.get("run_id"))
        .and_then(Value::as_str)
        != Some(&q.run)
    {
        return Ok(unavailable("run-invalid"));
    }
    for entry in omitted.iter().filter_map(|p| p.strip_prefix(&dir)) {
        let first = entry.split('/').next();
        if matches!(first, Some(super::event::DIR | super::pin::DIR)) {
            return Ok(unavailable("history-nonregular"));
        }
    }
    Ok(history::read(&session.ws.root, q))
}

pub(crate) fn answer(
    session: &Session<'_>,
    q: &Query,
    omitted: &[String],
) -> Result<(Answer, &'static str, Vec<String>)> {
    q.validate().map_err(|why| KbError::Refused(why.into()))?;
    let pair = sources(session, q, omitted)?;
    let [(prior, a), (current, b)] = binding::read(&session.ws.root, q, pair);
    let result = compare(a.as_ref(), b.as_ref());
    let prior = Reading {
        source: prior,
        outcome: a.as_ref().map(|o| o.outcome.name()),
    };
    let current = Reading {
        source: current,
        outcome: b.as_ref().map(|o| o.outcome.name()),
    };
    let answer = Answer {
        partial: exit_history::partial(result.as_ref()),
        rows: vec![render(q, &prior, &current, result)],
        ..Answer::default()
    };
    let args = vec![
        q.run.clone(),
        q.parent.clone(),
        q.gate.clone(),
        q.round.to_string(),
    ];
    Ok((answer, "plan-compare", args))
}

fn value(d: Delta) -> &'static str {
    match d {
        Delta::Same => "same",
        Delta::Changed => "changed",
        Delta::Unknown => "unknown",
    }
}

struct Reading {
    source: Source,
    outcome: Option<&'static str>,
}

impl Reading {
    fn json(&self) -> Value {
        let s = &self.source;
        json!({"round": s.round, "splice": s.splice, "evidence": s.evidence,
            "pin": s.pin, "reason": s.reason, "outcome": self.outcome})
    }

    fn line(&self, label: &'static str) -> More {
        let s = &self.source;
        let mut text = format!("round {}", s.round);
        if let Some(outcome) = self.outcome {
            text.push_str(&format!(" outcome={outcome}"));
        }
        if let Some(evidence) = &s.evidence {
            text.push_str(&format!(" evidence={evidence}"));
        }
        if let Some(pin) = &s.pin {
            text.push_str(&format!(" pin={pin}"));
        }
        if let Some(why) = s.reason {
            text.push_str(&format!(" unknown: {why}"));
        }
        More {
            label,
            text,
            path: s.splice.clone(),
            ..More::default()
        }
    }
}

fn explanation(pair: Option<Comparison>, prior: &Source, current: &Source) -> Option<String> {
    let Some(c) = pair else {
        if prior.reason.is_some() || current.reason.is_some() {
            return Some("unbound-source".into());
        }
        // Both boundaries have the requested consecutive ranks and nonempty references.
        return Some("context-changed".into());
    };
    let mut gaps = Vec::new();
    if c.subject == Delta::Unknown {
        gaps.push("subject-unavailable");
    }
    if c.inputs == Delta::Unknown {
        gaps.push("premise-order-unavailable");
    }
    if c.definition == Delta::Unknown {
        gaps.push("definition-unavailable");
    }
    if c.outcome == Delta::Unknown {
        gaps.push(match c.definition {
            Delta::Changed => "definition-changed",
            Delta::Unknown => "outcome-not-comparable",
            Delta::Same => "outcome-unresolved",
        });
    }
    (!gaps.is_empty()).then(|| gaps.join(","))
}

fn render(q: &Query, prior: &Reading, current: &Reading, pair: Option<Comparison>) -> Row {
    let reason = explanation(pair, &prior.source, &current.source);
    let reuse = pair.map(|c| c.reused);
    let filed = match reuse {
        Some(true) => "one receipt reused",
        Some(false) => "distinct filings",
        None => "receipt reuse unknown",
    };
    let mut row = Row {
        kind: "comparison",
        id: q.parent.clone(),
        text: format!("run={} gate={} {filed}", q.run, q.gate),
        more: vec![prior.line("prior"), current.line("current")],
        extra: vec![
            ("run", json!(q.run)),
            ("gate", json!(q.gate)),
            ("prior", prior.json()),
            ("current", current.json()),
            ("reused", json!(reuse)),
            ("reason", json!(reason)),
        ],
        ..Row::default()
    };
    for (name, d) in [
        ("subject", pair.map(|c| c.subject)),
        ("inputs", pair.map(|c| c.inputs)),
        ("definition", pair.map(|c| c.definition)),
        ("outcome", pair.map(|c| c.outcome)),
    ] {
        let word = value(d.unwrap_or(Delta::Unknown));
        row.text.push_str(&format!(" {name}={word}"));
        row.extra.push((name, json!(word)));
    }
    if let Some(why) = reason {
        row.text.push_str(&format!(" reason={why}"));
    }
    row
}
