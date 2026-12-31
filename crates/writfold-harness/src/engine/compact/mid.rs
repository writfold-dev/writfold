//! Mid-turn compaction helpers and engine transitions (#1588,
//! `spec/HarnessCutInTurn.tla`): session-scoped request spacing, stated-size
//! estimation for unsent rows, the weighing guard at the second mark
//! (`CreditSpared`), summary allowance charging, and the deduplicated skip
//! notice row.
use super::{Compacting, notice};
use crate::{
    engine::Engine,
    event::{Command, Released, Weight},
    id::{AgentId, CutId},
    site::Site,
};
use writfold_core::native::{
    budget,
    compact::{Before, before},
    turn::Phase,
};

/// Requests of the session between gap-allowed tries under the second mark,
/// and between summaries at either mark (`spec/HarnessCutInTurn.tla`).
pub const COMPACT_GAP: u64 = 8;

/// Characters per token for the unsent estimate, matching `provider::digest`.
const CHARS_PER_TOKEN: u64 = 4;

/// Default stated token ceiling for one held picture (`docs/rfcs/2026-12-26-pictures-as-content.md`).
pub const PICTURE_TOKENS: u64 = 4_096;

/// Session-level compaction tracking kept across turns.
#[derive(Debug)]
pub(crate) struct State {
    next_cut: u64,
    /// Main-agent requests sent since the last gap-allowed try (or start/resume),
    /// capped at [`COMPACT_GAP`].
    pub since: u64,
    /// When the last cut returned [`crate::event::Cut::Tiny`], the byte length
    /// of the rows that did not fit; cleared once a cut succeeds or on resume.
    pub no_room_owed: Option<usize>,
    /// The last mid-turn skip reason shown in this turn, so repeated skips at
    /// the second mark with the same reason do not repeat the row.
    pub last_skip: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            next_cut: 0,
            since: COMPACT_GAP,
            no_room_owed: None,
            last_skip: None,
        }
    }
}

impl State {
    pub(crate) fn fresh_cut(&mut self) -> CutId {
        self.next_cut = self.next_cut.saturating_add(1);
        CutId(self.next_cut)
    }

    pub(crate) fn resumed(&mut self) {
        self.since = COMPACT_GAP;
        self.no_room_owed = None;
        self.last_skip = None;
    }

    pub(crate) fn sent_request(&mut self) {
        self.since = self.since.saturating_add(1).min(COMPACT_GAP);
    }
}

/// Extra state carried by a compaction triggered inside a turn.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MidTurn {
    /// Whether `native::compact::before` asked for a summary.
    pub want_summary: bool,
    /// True when the gap had not passed (`since < COMPACT_GAP`) and only the
    /// second mark triggered this try.
    pub forced: bool,
    /// Tokens last reported by the provider when the cut was decided.
    pub reported: u64,
    /// Estimated tokens appended since `reported` when the cut was decided.
    pub added: u64,
}

impl Engine {
    /// Check `native::compact::before` right before a main-agent request
    /// leaves. Returns `true` if a mid-turn cut holds the request.
    pub(crate) fn maybe_cut_before(
        &mut self,
        agent: AgentId,
        released: &mut Vec<Released>,
        out: &mut Vec<Command>,
    ) -> bool {
        if agent != AgentId::MAIN || self.compacting.is_some() {
            return false;
        }
        let (limit, hard) = self.limits.compact;
        let Some(state) = self.agents.get(&agent) else {
            return false;
        };
        if state.cut_tried {
            return false;
        }
        let reported = state.context.unwrap_or(0);
        let added = added_tokens(released);
        // `Engine::request` already spent 1 request for this waiting request.
        let left = state.budget.fuel.saturating_add(1);
        let Before::Cut { summary } = before(
            reported,
            added,
            limit,
            hard,
            self.compact.since,
            COMPACT_GAP,
            left,
        ) else {
            return false;
        };
        let forced = self.compact.since < COMPACT_GAP;
        if !forced {
            self.compact.since = 0;
        }
        if let Some(state) = self.agents.get_mut(&agent) {
            state.cut_tried = true;
        }
        let id = self.compact.fresh_cut();
        let staged = std::mem::take(released);
        self.compacting = Some(Compacting {
            id,
            asked: None,
            awaiting_digest: false,
            rows: Vec::new(),
            owed: 0,
            words: None,
            keep: 0,
            summary: Err("it was not asked for".to_owned()),
            inside: Some(MidTurn {
                want_summary: summary,
                forced,
                reported,
                added,
            }),
        });
        out.push(Command::Weigh {
            agent,
            released: staged,
        });
        true
    }

    /// `pre-compact` passed: ask for a summary when allowed and budgeted,
    /// else move straight to `post-compact`.
    pub(super) fn after_pre_compact(&mut self, out: &mut Vec<Command>) {
        let inside = self.compacting.as_ref().and_then(|c| c.inside);
        let Some(mid) = inside else {
            self.ask_summary(out);
            return;
        };
        if !mid.want_summary {
            let why = match mid.forced {
                true => "skipped between summaries",
                false => "only one request left in this turn",
            };
            if let Some(active) = self.compacting.as_mut() {
                active.asked = None;
                active.summary = Err(why.to_owned());
            }
            self.compact_site(Site::PostCompact, out);
            return;
        }
        let charged = self.agents.get_mut(&AgentId::MAIN).is_some_and(|state| {
            let (next, may) = budget::spend(state.budget);
            state.budget = next;
            may
        });
        if charged {
            self.ask_summary(out);
        } else {
            if let Some(active) = self.compacting.as_mut() {
                active.asked = None;
                active.summary = Err("only one request left in this turn".to_owned());
            }
            self.compact_site(Site::PostCompact, out);
        }
    }

    /// A main-agent request is actually leaving now: clear the per-request
    /// cut flag and advance the session's spacing count.
    pub(crate) fn note_main_request_sent(&mut self) {
        if let Some(state) = self.agents.get_mut(&AgentId::MAIN) {
            state.cut_tried = false;
        }
        self.compact.sent_request();
    }

    /// An interrupt ends a turn and gives up any mid-turn cut in progress;
    /// the conversation is left as it was (`GivenUp`).
    pub(crate) fn abort_mid_turn_cut(&mut self, agent: AgentId) {
        if agent == AgentId::MAIN
            && self
                .compacting
                .as_ref()
                .is_some_and(|active| active.inside.is_some())
        {
            self.compacting = None;
        }
    }

    /// A session resumed: spacing restarts at [`COMPACT_GAP`] and prior
    /// no-room state clears.
    pub(crate) fn compact_resumed(&mut self) {
        self.compact.resumed();
    }

    /// Clear per-turn skip deduplication when a main turn ends.
    pub(crate) fn compact_turn_ended(&mut self, agent: AgentId) {
        if agent == AgentId::MAIN {
            self.compact.last_skip = None;
        }
    }

    /// Send the turn's waiting request now that its cut attempt ended,
    /// picking up any messages typed while the cut ran and without spending
    /// a second request from the allowance.
    pub(super) fn resume_held_request(&mut self, out: &mut Vec<Command>) {
        if self.phase(AgentId::MAIN) != Some(Phase::Model) {
            return;
        }
        if let Some(state) = self.agents.get_mut(&AgentId::MAIN) {
            state.paid = true;
        }
        self.request(AgentId::MAIN, out);
    }

    pub(super) fn note_mid_skip(&mut self, reason: &str, mid: MidTurn, out: &mut Vec<Command>) {
        if self.compact.last_skip.as_deref() == Some(reason) {
            return;
        }
        self.compact.last_skip = Some(reason.to_owned());
        out.push(notice(&skip_notice(reason, mid, self.limits.compact.1)));
    }
}

/// Estimated tokens for the unsent rows appended since the provider's last
/// response (characters divided by four, matching the room count).
pub(crate) fn added_tokens(released: &[Released]) -> u64 {
    let chars: usize = released.iter().map(row_chars).sum();
    u64::try_from(chars).unwrap_or(u64::MAX) / CHARS_PER_TOKEN
}

fn row_chars(row: &Released) -> usize {
    match row {
        Released::Prompt { text, .. } => text.len(),
        Released::Result { outcome, .. } => {
            let text_chars = outcome
                .text
                .trim_end()
                .len()
                .saturating_add(1)
                .saturating_add(outcome.trailer().len());
            with_pictures(text_chars, &outcome.pictures)
        }
        Released::Refusal { reason, fix, .. } => "refused: "
            .len()
            .saturating_add(reason.len())
            .saturating_add(
                fix.as_ref()
                    .map_or(0, |f| "; next: ".len().saturating_add(f.len())),
            ),
        Released::Attached { path, outcome, .. } => {
            let text_chars = path
                .len()
                .saturating_add(outcome.text.trim_end().len())
                .saturating_add(outcome.trailer().len())
                .saturating_add(80);
            with_pictures(text_chars, &outcome.pictures)
        }
        Released::NotAttached {
            path, reason, fix, ..
        } => path
            .len()
            .saturating_add(reason.len())
            .saturating_add(fix.as_ref().map_or(0, String::len))
            .saturating_add(24),
        Released::Note { source, text } => {
            source.len().saturating_add(text.len()).saturating_add(3)
        }
        Released::Start { rows, at } => rows.get(*at).map_or(0, |(source, text)| {
            source.len().saturating_add(text.len()).saturating_add(3)
        }),
        Released::Mail { text, .. } => text.len().saturating_add(48),
        Released::Interrupted { .. } => 105,
    }
}

fn with_pictures(text_chars: usize, pictures: &[crate::tool::Picture]) -> usize {
    if pictures.is_empty() {
        return text_chars;
    }
    let pics: Vec<writfold_core::native::picture::Pic> = pictures
        .iter()
        .map(|_| writfold_core::native::picture::Pic {
            tokens: PICTURE_TOKENS,
            held: true,
        })
        .collect();
    let total =
        writfold_core::native::picture::size(u64::try_from(text_chars).unwrap_or(u64::MAX), &pics);
    usize::try_from(total).unwrap_or(usize::MAX)
}

/// Whether a forced try at the second mark (`since < COMPACT_GAP`) would make
/// room: take the stated size below `hard`, with the owed rows of a prior
/// `Tiny` try counted in (`CreditSpared`, #1588).
pub(crate) fn makes_room(
    weight: Weight,
    mid: MidTurn,
    hard: u64,
    no_room_owed: Option<usize>,
) -> bool {
    if weight.dropped == 0 || hard == 0 {
        return false;
    }
    let total = mid.reported.saturating_add(mid.added);
    let dropped_tokens = u64::try_from(weight.dropped_chars).unwrap_or(u64::MAX) / CHARS_PER_TOKEN;
    if let Some(owed) = no_room_owed {
        if weight.room_left.is_none_or(|room| owed > room) {
            return false;
        }
        let owed_tokens = u64::try_from(owed).unwrap_or(u64::MAX) / CHARS_PER_TOKEN;
        return total
            .saturating_sub(dropped_tokens)
            .saturating_add(owed_tokens)
            < hard;
    }
    total.saturating_sub(dropped_tokens) < hard
}

/// One explanatory notice when a mid-turn cut does not run.
fn skip_notice(reason: &str, mid: MidTurn, hard: u64) -> String {
    let total = mid.reported.saturating_add(mid.added);
    let size = if mid.added > 0 {
        format!(
            " (about {} tokens: {} reported, the rest estimated)",
            commas(total),
            commas(mid.reported)
        )
    } else {
        String::new()
    };
    let next = if hard > 0 && total >= hard {
        "before the next request"
    } else if hard == 0 {
        "in 8 requests or at the turn's end (this model's window is not known, so there is no second mark)"
    } else {
        "in 8 requests or at the turn's end"
    };
    format!("not cut: {reason}{size}; the next try is {next}")
}

fn commas(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, ch) in digits.chars().rev().enumerate() {
        if at > 0 && at % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}
