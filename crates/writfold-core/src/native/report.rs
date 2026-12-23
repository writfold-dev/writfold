//! Whether a report about the tool may be posted now (#878,
//! `proofs/Calculus/Report.lean`, `docs/rfcs/2026-12-22-agent-reports.md`).
//! Nothing calls this yet. Whose fault it is, the deny list, whether a secret
//! was replaced, the digest the operator's answer names and the post itself are
//! the host's.
//!
//! Laws (each a theorem in `Calculus.Report`, linked by
//! `report_sendable_implements`): `report_off_never_sends`,
//! `report_ask_needs_answer`, `report_denied_never_sends`,
//! `report_not_ours_never_sends`, `report_sent_once`,
//! `report_sending_refuses`, `report_held_asks_when_unsure`,
//! `report_asks_only_unanswered`, `report_send_is_a_move`.
use super::approval::Standing;

/// Where a draft is in its life (`Life.report`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    /// Kept on this machine.
    Draft,
    /// A send was begun and its outcome is not known.
    Sending,
    /// Opened in the browser for the operator to post.
    Opened,
    Sent,
    /// The tracker already holds the fault.
    Known,
    Dropped,
}

/// What is known of a draft when its send is judged.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Facts {
    pub state: State,
    /// The fault is Writfold's, not an MCP server's or the project's.
    pub ours: bool,
    /// The deny list has a hit in the text.
    pub denied: bool,
    /// An operator's answer names the digest of exactly these bytes.
    pub answered: bool,
    /// Redaction replaced a secret in the text.
    pub secret: bool,
}

/// Why a draft is not sent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Why {
    Off,
    NotOurs,
    Denied,
    /// An earlier send is unresolved: the tracker is looked at first.
    Unresolved,
    /// Sent, already on the tracker, or dropped.
    Closed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verdict {
    Send,
    Ask,
    Refuse(Why),
}

/// Whether the draft may be posted, under the effective standing of the
/// `report` effect.
pub fn sendable(standing: Standing, facts: &Facts) -> Verdict {
    if let Standing::Off = standing {
        return Verdict::Refuse(Why::Off);
    }
    if !facts.ours {
        return Verdict::Refuse(Why::NotOurs);
    }
    if facts.denied {
        return Verdict::Refuse(Why::Denied);
    }
    match facts.state {
        State::Sending => Verdict::Refuse(Why::Unresolved),
        State::Sent | State::Known | State::Dropped => Verdict::Refuse(Why::Closed),
        State::Draft | State::Opened => match standing {
            Standing::Held if facts.secret && !facts.answered => Verdict::Ask,
            Standing::Ask if !facts.answered => Verdict::Ask,
            Standing::Held | Standing::Ask => Verdict::Send,
            Standing::Off => Verdict::Refuse(Why::Off),
        },
    }
}

#[cfg(test)]
mod tests;
