//! Refused-text withholding in a provider conversation (#1598):
//! wires the proved `native::withhold::{classify_status, take, retry}` kernels
//! over the Responses adapter's conversation items, syncing `text_withheld` to
//! the journal BEFORE resending once.
use super::OpenAi;
use super::history::Item;
use crate::journal::withhold::TextWithheld as JournalLine;
use std::collections::BTreeSet;
use std::sync::Arc;
use writfold_core::native::withhold::{HttpStatus, Unit, classify_status, retry, take};
use writfold_harness::{
    id::{AgentId, CallId},
    port::ModelStep,
    tool::{
        TextWithheld, WithheldEntry,
        withhold::{one_line, replacement_line},
    },
};

/// Durable sink for `text_withheld` journal lines (fsynced before retry).
pub trait WithholdJournal: Send + Sync {
    fn text_withheld(&self, line: &JournalLine) -> Result<(), String>;
}

impl WithholdJournal for crate::journal::log::Log {
    fn text_withheld(&self, line: &JournalLine) -> Result<(), String> {
        self.text_withheld(line)
    }
}

/// Per-item withholding metadata carried on text-bearing conversation items.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TextMeta {
    /// Stable per-agent key: `"call:<id>"`, `"attach:<id>"`, or `"note:<seq>"`.
    pub item_ref: String,
    /// Operator-facing name (`read path`, `@path`, `note (source)`).
    pub label: String,
    /// Associated call ID when this item is a tool result or `@` attachment.
    pub call: Option<CallId>,
    /// True once a completed provider response has accepted this item.
    pub accepted: bool,
    /// Exact one-line wire replacement once withheld; original `text` stays intact.
    pub withheld: Option<String>,
}

impl TextMeta {
    pub fn new(item_ref: String, label: String, call: Option<CallId>) -> Self {
        TextMeta {
            item_ref,
            label,
            call,
            accepted: false,
            withheld: None,
        }
    }

    /// Synthetic harness placeholder already accepted (never withheld).
    pub fn accepted(item_ref: String, label: String) -> Self {
        TextMeta {
            item_ref,
            label,
            call: None,
            accepted: true,
            withheld: None,
        }
    }
}

/// Provider-side text-withholding state stored inside `History` (keeps `OpenAi`
/// within its 20-field structure budget).
#[derive(Default)]
pub struct State {
    pub journal: Option<Arc<dyn WithholdJournal>>,
    /// Agents whose current in-flight request is already the one automatic retry.
    pub retried: BTreeSet<AgentId>,
    /// Monotonic request counter for `text_withheld` journal lines.
    pub next_request: u64,
}

impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WithholdState")
            .field("has_journal", &self.journal.is_some())
            .field("retried", &self.retried)
            .field("next_request", &self.next_request)
            .finish()
    }
}

/// Attach the durable session journal sink for `text_withheld` lines (#1598).
pub(crate) fn attach_journal(openai: &mut OpenAi, journal: Arc<dyn WithholdJournal>) {
    openai.history.withhold.journal = Some(journal);
}

/// Replay durable `text_withheld` journal lines into `openai`'s recalled
/// history so a resume sends the exact same withheld bytes (#1598).
pub(crate) fn recover_withheld(openai: &mut OpenAi, records: &[JournalLine]) {
    for rec in records {
        openai.history.withhold.next_request =
            openai.history.withhold.next_request.max(rec.request);
        openai
            .history
            .apply_withheld(rec.agent, &rec.item_ref, &rec.replacement);
    }
}

/// Inspect one landed response in `reply.rs`: on HTTP 400/413/422 refusal,
/// withhold every unaccepted result, attachment, and note, fsync the journal
/// line for each before resending, and retry at most once.
pub(in crate::provider) fn finish_openai(
    openai: &mut OpenAi,
    agent: AgentId,
    mut steps: Vec<ModelStep>,
) -> Vec<ModelStep> {
    let failed_why = steps.iter().find_map(|s| match s {
        ModelStep::Failed(why) => Some(why.clone()),
        _ => None,
    });
    let Some(why) = failed_why else {
        openai.history.withhold.retried.remove(&agent);
        return steps;
    };
    let status_code = openai
        .sent
        .get(&agent)
        .and_then(|s| s.last_fault.1)
        .unwrap_or(0);
    if classify_status(status_code) != HttpStatus::Refused {
        openai.history.withhold.retried.remove(&agent);
        return steps;
    }
    let Some(notice) = settle_refused(openai, agent, status_code, &why) else {
        return steps;
    };
    if notice.resent {
        return vec![ModelStep::TextWithheld(Box::new(notice))];
    }
    steps.insert(0, ModelStep::TextWithheld(Box::new(notice)));
    steps
}

fn unit_word(unit: Unit) -> &'static str {
    match unit {
        Unit::Result => "result",
        Unit::Attachment => "attachment",
        Unit::Note => "note",
        Unit::Call => "call",
        Unit::Prompt => "prompt",
    }
}

fn item_unit_and_meta(item: &Item) -> Option<(Unit, bool, Option<&TextMeta>, &str)> {
    match item {
        Item::Output { text, meta, .. } => Some((Unit::Result, meta.accepted, Some(meta), text)),
        Item::Attached { text, meta, .. } => {
            Some((Unit::Attachment, meta.accepted, Some(meta), text))
        }
        Item::User { text, meta } => Some((Unit::Note, meta.accepted, Some(meta), text)),
        Item::Call { .. } => Some((Unit::Call, false, None, "")),
        Item::Prompt(_) => Some((Unit::Prompt, false, None, "")),
        Item::Left(_) | Item::Said(_) | Item::Start(..) => None,
    }
}

fn collect_candidates(
    openai: &OpenAi,
    agent: AgentId,
    status_code: u16,
    reason: &str,
    request: u64,
) -> Vec<(usize, JournalLine)> {
    let mut out = Vec::new();
    for (idx, item) in openai.history.items_slice(agent).iter().enumerate() {
        let Some((unit, accepted, meta, raw_text)) = item_unit_and_meta(item) else {
            continue;
        };
        if meta.is_some_and(|m| m.withheld.is_some()) {
            continue;
        }
        if !take(unit, accepted, status_code) {
            continue;
        }
        let Some(meta) = meta else {
            continue;
        };
        let chars = raw_text.chars().count();
        let clean_reason = one_line(reason);
        let replacement = replacement_line(&clean_reason, chars);
        out.push((
            idx,
            JournalLine {
                agent,
                item_ref: meta.item_ref.clone(),
                unit: unit_word(unit).to_owned(),
                label: meta.label.clone(),
                chars,
                status: status_code,
                reason: clean_reason,
                replacement,
                request,
                call: meta.call,
            },
        ));
    }
    out
}

fn settle_refused(
    openai: &mut OpenAi,
    agent: AgentId,
    status_code: u16,
    reason: &str,
) -> Option<TextWithheld> {
    let already_retried = openai.history.withhold.retried.contains(&agent);
    let next_req = openai.history.withhold.next_request.saturating_add(1);
    let candidates = collect_candidates(openai, agent, status_code, reason, next_req);
    if candidates.is_empty() {
        openai.history.withhold.retried.remove(&agent);
        return None;
    }
    openai.history.withhold.next_request = next_req;
    let journal = openai.history.withhold.journal.clone();
    let mut entries = Vec::with_capacity(candidates.len());
    let mut calls = Vec::new();
    let mut all_synced = true;
    for (idx, line) in candidates {
        if let Some(j) = &journal
            && j.text_withheld(&line).is_err()
        {
            all_synced = false;
            break;
        }
        openai
            .history
            .set_withheld_at(agent, idx, line.replacement.clone());
        if let Some(call) = line.call {
            calls.push(call);
        }
        entries.push(WithheldEntry {
            label: line.label,
            chars: line.chars,
        });
    }
    if entries.is_empty() {
        openai.history.withhold.retried.remove(&agent);
        return None;
    }
    let resent = all_synced && retry(status_code, entries.len(), already_retried);
    if resent {
        openai.history.withhold.retried.insert(agent);
    } else {
        openai.history.withhold.retried.remove(&agent);
    }
    Some(TextWithheld {
        status: status_code,
        reason: one_line(reason),
        items: entries,
        calls,
        resent,
    })
}
