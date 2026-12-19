//! A gate's change base (#507, `docs/rfcs/2026-12-18-gate-change-base.md`):
//! a mechanical or observed repository gate may declare `base = "<revision>"`,
//! `{base}` in its `argv` is the merge base of that revision and the judged
//! commit, and the receipt records the name given and that commit. The base
//! is one more pin beside a gate's premises ([`super::premise`]): the
//! receipt decides only while the base still resolves to the one commit it
//! recorded.
//!
//! The caller resolves the base (exactly one commit, or not) and looks up
//! what the receipt recorded; the decisions are here. Whether a pin is
//! required is the *definition's* word (`declared`), never the caller's: a
//! reader that supplies no base pin cannot get a current answer from a
//! definition that declares one. With no base declared or recorded,
//! [`evidence`] is exactly [`super::premise::evidence`], so a gate without
//! `base` decides, and writes its receipts, as before.
//!
//! In the Charon `start_from` list (the whole module);
//! `proofs/Writfold/GateBase.lean` proves it for every input.

use super::premise;
use super::{Ending, Evidence, Kept, Outcome, Recorded, input};
use crate::pin::Pin;

/// What a gate's change base is, for one receipt read against one
/// definition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Base {
    /// The definition declares a `base`.
    pub declared: bool,
    /// The receipt recorded one.
    pub recorded: bool,
    /// The base's pin ([`pin`]); read only when the definition declares one.
    pub pin: Pin,
}

/// The pin of a receipt's base: `recorded` is the commit the receipt
/// recorded (empty when it recorded none), `present` the commit the base
/// resolves to now, read only when `resolved` (exactly one commit answers).
/// A base that does not resolve is [`Pin::Unreadable`]: never held, and
/// never moved (law R).
pub fn pin(recorded: &[u8], resolved: bool, present: &[u8]) -> Pin {
    premise::pin(recorded, resolved, present)
}

/// Whether a receipt's base pin is required to hold: exactly when the
/// definition declares a base.
fn pins_hold(base: &Base) -> bool {
    match base.pin {
        Pin::Held => true,
        Pin::Moved | Pin::Aged | Pin::Unreadable => !base.declared,
    }
}

/// A receipt compared with the present under its premises and its base:
/// [`premise::evidence`], about the current definition only when the
/// definition declares a base exactly when the receipt recorded one, and
/// about the present only while the base pin holds, if one is declared. The
/// outcome and whether it is bound are the receipt's own: a base never
/// stands in for the subject, the run or the check's answer.
pub fn evidence(
    receipt: &Recorded,
    definition: &[u8],
    content: &[u8],
    same_set: bool,
    base: &Base,
    pins: &[Pin],
) -> Evidence {
    let e = premise::evidence(receipt, definition, content, same_set, pins);
    Evidence {
        outcome: e.outcome,
        same_definition: e.same_definition && base.declared == base.recorded,
        same_scope: e.same_scope && pins_hold(base),
        bound: e.bound,
    }
}

/// Whether the base resolved differently after the command than before: an
/// answer that is missing on either side, or not the same commit.
pub fn moved_during(before: &[u8], after: &[u8]) -> bool {
    before.is_empty() || after.is_empty() || !crate::bytes::same(before, after)
}

/// Whether a receipt's base is the one a receiver measures from (#507,
/// second slice). `declared`: the gate's definition declares a base;
/// `named`: the receiver named one; `recorded` the commit the receipt
/// recorded (empty when it recorded none); `receiver` the merge base of the
/// receiver's revision and the candidate. A gate with no base, or a receiver
/// that named none, binds nothing; otherwise the receipt must have recorded
/// exactly the receiver's commit.
pub fn receiver_binds(declared: bool, named: bool, recorded: &[u8], receiver: &[u8]) -> bool {
    !declared
        || !named
        || (!recorded.is_empty() && !receiver.is_empty() && crate::bytes::same(recorded, receiver))
}

/// [`super::input::outcome`] of a run whose base was resolved before and
/// after the command: a base that moved while it ran counts as inputs that
/// did not hold, so the result is about no single change set and is
/// unknown. A gate with no base passes the same bytes twice, which changes
/// nothing.
pub fn outcome(
    ending: Ending,
    subject_moved: bool,
    answered: bool,
    kept: Kept,
    inputs_held: bool,
    before: &[u8],
    after: &[u8],
) -> Outcome {
    input::outcome(
        ending,
        subject_moved,
        answered,
        kept,
        inputs_held && !moved_during(before, after),
    )
}

#[cfg(test)]
mod tests;
