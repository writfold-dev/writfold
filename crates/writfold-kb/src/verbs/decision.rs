//! The two independent readings of one live decision (#422). Only the
//! binding is reported by `status` and by historical reads.
mod details;
mod evidence;

use super::decision_source::Gap;
use crate::emit::{Answer, More};
use crate::index::query::Rec;
use serde_json::json;
use writfold_core::guard::Fact;
use writfold_core::readings::{self, Workflow};
use writfold_sources::documents::parse_document;
use writfold_sources::material::{MaterialIdentity, material_revision};

pub(super) use evidence::{context, why};

fn count(answer: &mut Answer, name: &'static str, n: usize) {
    if n == 0 {
        return;
    }
    if let Some((_, total)) = answer.counts.iter_mut().find(|(key, _)| *key == name) {
        *total = total.saturating_add(n);
    } else {
        answer.counts.push((name, n));
    }
}

fn valid(pin: &str) -> bool {
    pin.strip_prefix("design-v3:").is_some_and(|digest| {
        digest.len() == 64
            && digest
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
    })
}

pub(super) fn acceptance(rec: &Rec, source: &Result<String, Gap>, answer: &mut Answer) -> More {
    let document = source
        .as_deref()
        .ok()
        .and_then(|text| parse_document(text).ok());
    let workflow = match document.as_ref().map(|d| d.field("workflow_version")) {
        Some(None | Some("2")) => Workflow::Earlier,
        Some(Some("3")) => Workflow::V3,
        Some(Some(_)) | None => Workflow::Other,
    };
    let pin = document.as_ref().and_then(|d| d.field("accepted_revision"));
    let recorded = pin.map(|s| if valid(s) { s } else { "" });
    let projection = document
        .as_ref()
        .filter(|_| workflow == Workflow::V3)
        .and_then(|d| material_revision(d).ok());
    let present = match &projection {
        Some(MaterialIdentity::Design(id)) => Some(id.as_str()),
        Some(MaterialIdentity::Legacy(_)) | None => None,
    };
    let binding = readings::binding(
        workflow,
        recorded.map(str::as_bytes),
        present.map(str::as_bytes),
    );
    answer.partial |= binding.partial;
    let mut extra = Vec::new();
    let (status, text) = match binding.matches {
        Fact::Met => ("unchanged", "unchanged".to_owned()),
        Fact::Unmet => {
            answer.flagged = true;
            count(answer, "acceptance_changed", 1);
            let (old, now) = (recorded.unwrap_or_default(), present.unwrap_or_default());
            extra.extend([("recorded", json!(old)), ("present", json!(now))]);
            ("changed", format!("changed recorded={old} present={now}"))
        }
        Fact::Unknown => {
            count(answer, "acceptance_unavailable", 1);
            let reason = match (source, workflow, recorded) {
                (Err(Gap::Limit), _, _) => "limit",
                _ if document.is_none() => "unreadable",
                (_, Workflow::Earlier, None) => "legacy",
                (_, Workflow::V3, None) => "missing",
                (_, Workflow::V3, Some("")) => "invalid",
                (_, Workflow::V3, _) => "unreadable",
                (_, Workflow::Earlier, Some(_)) | (_, Workflow::Other, _) => "unsupported",
            };
            extra.push(("reason", json!(reason)));
            ("unavailable", format!("unavailable ({reason})"))
        }
    };
    let line = document
        .as_ref()
        .filter(|_| pin.is_some())
        .map_or(rec.line, |d| {
            crate::parse::field_line(d.text(), "accepted_revision")
        });
    More {
        label: "acceptance",
        text,
        path: Some(rec.path.clone()),
        line: Some(line),
        status: Some(status.into()),
        extra,
        ..More::default()
    }
}
