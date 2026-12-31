//! What a model has been told and has said, per agent. The engine hands
//! over only what is new since the last request; the conversation is the
//! adapter's, rebuilt only from those releases and the model's own replies,
//! so the same events always make the same request.
mod cut;
mod item;
mod one;

pub use item::Item;
use item::{attached_item, call_label};

use super::pictures::HeldPic;
use super::replayed::{self, Kept};
use super::tools::again;
use serde_json::Value;
use std::collections::BTreeMap;
use writfold_core::native::picture::Takes;
use writfold_harness::{
    bus::format_mail,
    event::{Cut, Released, Weight},
    id::AgentId,
    port::Past,
};

/// What a call says that a turn cut short left unanswered.
const INTERRUPTED: &str = "no result: the turn was interrupted; the call may have taken effect, so check before trying it again";
/// What stands before a summary, so nothing takes it for a record.
pub const SUMMARY: &str = "[summary written by the model before the cut: derived, not evidence]";

#[derive(Debug, Default)]
struct One {
    items: Vec<Item>,
    /// The responses whose own output items are sent in place of ours.
    kept: Vec<Kept>,
    /// The provider's IDs of the calls the engine has not answered yet, in
    /// the order written: the engine releases a step's calls in that order.
    awaiting: std::collections::VecDeque<String>,
    /// Those `close` answered in our words whose rows may still come: a cut
    /// closes before the engine's rows leave with the next request.
    closed: std::collections::VecDeque<String>,
    /// Items appended since the last completed response that no request has
    /// carried yet: a cut keeps at least these (`cut_keeps_unsent`, #1588).
    unsent: usize,
    /// How many calls of an earlier process were taken back for this agent:
    /// per-agent so sibling activity never changes this agent's IDs (#1838).
    recalled: usize,
    /// Monotonic per-agent sequence for `Note` items (`"note:<seq>"`, #1598).
    note_seq: u64,
}

/// Every agent's conversation.
#[derive(Debug, Default)]
pub struct History {
    agents: BTreeMap<AgentId, One>,
    /// Refused-text withholding journal and retry state (#1598).
    pub(super) withhold: super::withhold::State,
}

impl History {
    /// Take what the engine released for the next request.
    pub fn release(&mut self, agent: AgentId, released: &[Released]) {
        let one = self.agents.entry(agent).or_default();
        let before = one.items.len();
        for row in released {
            match row {
                Released::Prompt { text, blocks } => {
                    // A turn cut short leaves its call unanswered, which
                    // the provider refuses. The call may have run.
                    one.close(INTERRUPTED);
                    let framed = writfold_harness::event::format_prompt(text, blocks);
                    one.items.push(Item::Prompt(framed));
                }
                Released::Result { call, outcome } => {
                    let text = format!("{}\n{}", outcome.text.trim_end(), outcome.trailer());
                    let pics: Vec<HeldPic> = outcome
                        .pictures
                        .iter()
                        .cloned()
                        .map(|meta| HeldPic::from_meta(*call, meta))
                        .collect();
                    let source = outcome.receipt.source.as_deref();
                    one.answer(Some(*call), text, pics, source);
                }
                Released::Attached {
                    path,
                    call,
                    outcome,
                } => one.items.push(attached_item(path, *call, outcome)),
                Released::NotAttached {
                    path, reason, fix, ..
                } => {
                    let next = fix.as_deref().map(|fix| format!("; next: {fix}"));
                    one.push_note(
                        format!("not attached ({path})"),
                        format!(
                            "[not attached: {path}] {reason}{}",
                            next.unwrap_or_default()
                        ),
                    );
                }
                Released::Refusal { call, reason, fix } => {
                    let next = fix.as_deref().map(|fix| format!("; next: {fix}"));
                    one.answer(
                        Some(*call),
                        format!("refused: {reason}{}", next.unwrap_or_default()),
                        Vec::new(),
                        None,
                    );
                }
                Released::Interrupted { .. } => one.interrupted(),
                Released::Note { source, text } => {
                    // A call left unanswered by the sitting before is closed
                    // first: its output follows it directly.
                    if source == writfold_harness::engine::RESUMED_SOURCE {
                        one.close(INTERRUPTED);
                    }
                    one.push_note(format!("note ({source})"), format!("[{source}] {text}"));
                }
                Released::Start { rows, at } => {
                    one.items.push(Item::Start(rows.clone(), *at));
                }
                Released::Mail {
                    from,
                    from_address,
                    text,
                } => {
                    one.push_note(
                        format!("mail ({from_address})"),
                        format_mail(from_address, *from, text),
                    );
                }
            }
        }
        one.unsent = one
            .unsent
            .saturating_add(one.items.len().saturating_sub(before));
    }

    /// Go back to before the operator's `passed`-th prompt (from 0): it
    /// and everything after it leave the conversation (#454). `false`
    /// when there is no such prompt.
    pub fn rewind(&mut self, agent: AgentId, passed: usize) -> bool {
        let Some(one) = self.agents.get_mut(&agent) else {
            return false;
        };
        let at = (one.items.iter().enumerate())
            .filter(|(_, item)| matches!(item, Item::Prompt(_)))
            .nth(passed)
            .map(|(at, _)| at);
        let Some(at) = at else {
            return false;
        };
        one.items.truncate(at);
        one.awaiting.clear();
        one.closed.clear();
        one.unsent = 0;
        let len = one.items.len();
        one.kept.retain(|kept| kept.at + kept.covers <= len);
        true
    }

    /// Keep what the model said, once its response completed.
    pub fn said(&mut self, agent: AgentId, text: &str, calls: Vec<(String, String, String)>) {
        let one = self.agents.entry(agent).or_default();
        // Every item sent in the completed request was accepted by the provider (#1598).
        for item in &mut one.items {
            item.mark_accepted();
        }
        if !text.is_empty() {
            one.items.push(Item::Said(text.to_owned()));
        }
        // Every row of the step before has left by now.
        one.closed.clear();
        one.unsent = 0;
        for (id, name, arguments) in calls {
            one.awaiting.push_back(id.clone());
            one.items.push(Item::Call {
                id,
                name,
                arguments,
            });
        }
    }

    /// Take back what an earlier process heard and was told (a resume).
    /// Where the response's own items are journaled they give the calls
    /// their IDs back, so the request has the bytes it had; else the calls
    /// get new ones, an ID only pairing a call with its output.
    pub fn recall(&mut self, agent: AgentId, past: Past<'_>) {
        match past {
            Past::Released(released) => self.release(agent, released),
            Past::Said { text, calls, items } => {
                let own = items.and_then(|(items, _)| replayed::calls(items, calls.len()));
                let whole = own.is_some().then_some(items).flatten();
                let one = self.agents.entry(agent).or_default();
                let calls = own.unwrap_or_else(|| {
                    (calls.iter())
                        .map(|call| {
                            one.recalled += 1;
                            (
                                format!("call_resumed_{}", one.recalled),
                                call.tool.clone(),
                                // What did not read is shown again as it came.
                                if call.unread {
                                    call.args.clone()
                                } else {
                                    again::encode(&call.tool, &call.subject, &call.args)
                                },
                            )
                        })
                        .collect()
                });
                self.said(agent, text, calls);
                if let Some((items, mark)) = whole {
                    self.keep(agent, items, mark);
                }
            }
            Past::Dropped => {
                self.drop_kept(agent, |_| true);
            }
        }
    }

    /// Send the response's own `items` in place of what [`History::said`]
    /// just made of it. They are kept only when they account for all of it.
    pub fn keep(&mut self, agent: AgentId, items: &[String], mark: &str) {
        let Some(one) = self.agents.get_mut(&agent) else {
            return;
        };
        let covers = (one.items.iter().rev())
            .take_while(|item| matches!(item, Item::Call { .. }))
            .count();
        let said = one.items.len().checked_sub(covers + 1);
        let said = replayed::says(items)
            && said.is_some_and(|at| matches!(one.items.get(at), Some(Item::Said(_))));
        let covers = covers + usize::from(said);
        if covers == 0 || items.is_empty() {
            return;
        }
        one.kept.push(Kept {
            at: one.items.len() - covers,
            covers,
            mark: mark.to_owned(),
            items: items.to_vec(),
        });
    }

    /// Count kept items matching `foreign` without removing them (so a
    /// switch back to the original provider restores its items, #1124).
    pub fn foreign_kept_count(&self, agent: AgentId, foreign: impl Fn(&Kept) -> bool) -> usize {
        let Some(one) = self.agents.get(&agent) else {
            return 0;
        };
        one.kept
            .iter()
            .filter(|kept| foreign(kept))
            .map(|kept| kept.items.len())
            .sum()
    }

    /// Stop sending the items of each response `gone` picks: how many
    /// items that was. What they said and called stays, in our own form.
    pub fn drop_kept(&mut self, agent: AgentId, gone: impl Fn(&Kept) -> bool) -> usize {
        let Some(one) = self.agents.get_mut(&agent) else {
            return 0;
        };
        let count = (one.kept.iter().filter(|kept| gone(kept)))
            .map(|kept| kept.items.len())
            .sum();
        one.kept.retain(|kept| !gone(kept));
        count
    }

    /// All agents that have a conversation in history.
    pub fn agents(&self) -> Vec<AgentId> {
        self.agents.keys().copied().collect()
    }

    /// Mutable references to every picture in `agent`'s conversation, oldest first.
    pub fn pictures_mut(&mut self, agent: AgentId) -> Vec<&mut HeldPic> {
        let Some(one) = self.agents.get_mut(&agent) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for item in &mut one.items {
            match item {
                Item::Output { pictures, .. } | Item::Attached { pictures, .. } => {
                    out.extend(pictures.iter_mut());
                }
                _ => {}
            }
        }
        out
    }

    /// The conversation as it is sent (picture-free default for tests).
    #[cfg(test)]
    pub fn wire(&self, agent: AgentId) -> Vec<Value> {
        self.wire_with_owner(agent, Takes::Unstated, &BTreeMap::new(), None)
    }

    /// The conversation as it is sent, emitting kept output items ONLY when
    /// they match `owner` and are Responses-wire items (#1124).
    pub fn wire_with_owner(
        &self,
        agent: AgentId,
        takes: Takes,
        bytes: &BTreeMap<String, Vec<u8>>,
        owner: Option<&sha2::Sha256>,
    ) -> Vec<Value> {
        let Some(one) = self.agents.get(&agent) else {
            return Vec::new();
        };
        let mut wire = Vec::with_capacity(one.items.len());
        let mut at = 0;
        while let Some(item) = one.items.get(at) {
            match one.kept.iter().find(|kept| {
                kept.at == at
                    && !replayed::is_chat(&kept.items)
                    && owner.is_none_or(|o| kept.mark == replayed::mark(o, &kept.items))
            }) {
                Some(kept) => {
                    wire.extend(kept.wire());
                    at += kept.covers;
                }
                None => {
                    wire.push(item.wire_with(takes, bytes));
                    at += 1;
                }
            }
        }
        wire
    }

    /// What a cut would do now: the newest whole items that fit `room`
    /// characters (and never fewer than the unsent tail since the last
    /// response) are kept, by the proved `packet::cut` over the sizes with
    /// the newest first. Open calls are not closed here: an interrupt closes
    /// its turn's calls when it ends the turn, so `plan` is shown the items
    /// as they are (#1597, #1588).
    #[cfg(test)]
    pub fn weigh(&mut self, agent: AgentId, room: usize) -> Option<Weight> {
        self.weigh_in(
            agent,
            room,
            None,
            crate::providers::models::DEFAULT_IMAGE_TOKENS,
        )
    }

    /// Same as [`Self::weigh`], also computing how many characters of
    /// `context_room` remain after the kept items so a forced cut at the
    /// second mark knows whether previously owed rows fit (#1588).
    pub fn weigh_in(
        &mut self,
        agent: AgentId,
        room: usize,
        context_room: Option<usize>,
        image_tokens: u64,
    ) -> Option<Weight> {
        let one = self.agents.get(&agent)?;
        Some(one.weigh(room, context_room, image_tokens))
    }

    /// The items a cut keeping `keep` drops.
    pub fn dropped(&self, agent: AgentId, keep: usize) -> &[Item] {
        self.agents.get(&agent).map_or(&[], |one| one.dropped(keep))
    }

    /// Cut with default image token weight (for tests).
    #[cfg(test)]
    pub fn cut(
        &mut self,
        agent: AgentId,
        keep: usize,
        room: (usize, usize),
        summary: Option<&str>,
        inside: bool,
    ) -> Cut {
        self.cut_with(
            agent,
            keep,
            room,
            summary,
            inside,
            crate::providers::models::DEFAULT_IMAGE_TOKENS,
        )
    }

    /// Cut `agent`'s conversation to its newest `keep` items, when the
    /// `owed` characters of rows to put back afterwards fit the room that
    /// is left (`room` less what stays).
    pub fn cut_with(
        &mut self,
        agent: AgentId,
        keep: usize,
        room: (usize, usize),
        summary: Option<&str>,
        inside: bool,
        image_tokens: u64,
    ) -> Cut {
        let Some(one) = self.agents.get_mut(&agent) else {
            return Cut::Unsupported;
        };
        one.cut(keep, room, summary, inside, image_tokens)
    }

    pub(super) fn items_slice(&self, agent: AgentId) -> &[Item] {
        self.agents.get(&agent).map_or(&[], |one| &one.items)
    }

    pub(super) fn kept_slice(&self, agent: AgentId) -> &[Kept] {
        self.agents.get(&agent).map_or(&[], |one| &one.kept)
    }

    pub(super) fn set_withheld_at(&mut self, agent: AgentId, idx: usize, replacement: String) {
        if let Some(meta) = self
            .agents
            .get_mut(&agent)
            .and_then(|one| one.items.get_mut(idx))
            .and_then(Item::meta_mut)
        {
            meta.withheld = Some(replacement);
        }
    }

    pub(super) fn apply_withheld(&mut self, agent: AgentId, item_ref: &str, replacement: &str) {
        let Some(one) = self.agents.get_mut(&agent) else {
            return;
        };
        for item in &mut one.items {
            if let Some(meta) = item.meta_mut()
                && meta.item_ref == item_ref
            {
                meta.withheld = Some(replacement.to_owned());
            }
        }
    }

    #[cfg(test)]
    pub fn items(&self, agent: AgentId) -> &[Item] {
        self.items_slice(agent)
    }
}
