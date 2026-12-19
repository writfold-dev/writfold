//! Time-bound receipt judgments (#432, #433). These are the two entry
//! points for readers: apply the same clock to eligibility for selection
//! and to a named filing, independently of the aggregate gate result.

use crate::gate::base::{self, Base};
use crate::gate::{Evidence, Recorded};
use crate::ground::{self, ReceiptFacts};
use crate::grounding::Grounding;
use crate::pin::{Pin, timed};
use crate::verdict::Lifetime;

/// The judging definition and catalog supply `required` and `life`. Only
/// the filing under consideration supplies `recorded`.
pub struct ReceiptTime {
    pub required: bool,
    pub life: Option<Lifetime<i64>>,
    pub recorded: Option<i64>,
    pub now: Option<i64>,
}

/// Absence of an age requirement is neutral. Failure to read a required
/// input is not: even a resolved `Never` needs the filing and clock.
pub fn receipt_time(
    required: bool,
    life: Option<Lifetime<i64>>,
    recorded: Option<i64>,
    now: Option<i64>,
) -> Pin {
    if !required {
        return Pin::Held;
    }
    match (life, recorded, now) {
        (Some(l), Some(at), Some(t)) => timed(l, at, t),
        _ => Pin::Unreadable,
    }
}

/// Eligibility for ordered selection. The clock is not an optional member
/// of the list of premise pins, and the change base (#507) is the
/// definition's to require: [`base::evidence`] needs a [`Base`] from every
/// reader, so none can leave it out.
pub fn eligible(
    filing: &Recorded,
    definition: &[u8],
    content: &[u8],
    same_set: bool,
    pins: &[Pin],
    time: &ReceiptTime,
    base: &Base,
) -> Evidence {
    let mut e = base::evidence(filing, definition, content, same_set, base, pins);
    let age = receipt_time(time.required, time.life, time.recorded, time.now);
    e.same_scope = e.same_scope && matches!(age, Pin::Held);
    e
}

/// A path names a particular receipt. Another pass can change `gate_met`
/// but cannot supply the cited filing's instant.
pub fn of_receipt(facts: &ReceiptFacts, time: &ReceiptTime) -> Grounding {
    let own = receipt_time(time.required, time.life, time.recorded, time.now);
    match own {
        Pin::Held => ground::of_receipt(facts),
        Pin::Moved | Pin::Aged | Pin::Unreadable => Grounding::Ungrounded,
    }
}

#[cfg(test)]
mod tests {
    use super::{Grounding, Lifetime, Pin, ReceiptFacts, ReceiptTime, of_receipt, receipt_time};

    #[test]
    fn receipt_requires_its_own_instant_and_a_resolved_clock() {
        let never = Some(Lifetime::Never);
        assert_eq!(receipt_time(false, None, None, None), Pin::Held);
        assert_eq!(receipt_time(true, None, Some(0), Some(0)), Pin::Unreadable);
        assert_eq!(receipt_time(true, never, None, Some(0)), Pin::Unreadable);
        assert_eq!(receipt_time(true, never, Some(0), None), Pin::Unreadable);
        let pin =
            |at, now| receipt_time(true, Some(Lifetime::Default(i64::MAX)), Some(at), Some(now));
        assert_eq!(pin(i64::MIN, -1), Pin::Held);
        assert_eq!(pin(i64::MIN, 0), Pin::Aged);
        assert_eq!(pin(i64::MIN, i64::MAX), Pin::Aged);
        assert_eq!(pin(i64::MAX, i64::MIN), Pin::Held);
    }

    #[test]
    fn a_met_gate_cannot_refresh_a_named_filing() {
        let facts = ReceiptFacts {
            same_subject: true,
            same_definition: true,
            same_content: true,
            passed: true,
            gate_met: true,
        };
        let mut time = ReceiptTime {
            required: true,
            life: Some(Lifetime::Default(10)),
            recorded: Some(90),
            now: Some(100),
        };
        assert_eq!(of_receipt(&facts, &time), Grounding::Grounded);
        time.now = Some(101);
        assert_eq!(of_receipt(&facts, &time), Grounding::Ungrounded);
        time.now = None;
        assert_eq!(of_receipt(&facts, &time), Grounding::Ungrounded);
        time.required = false;
        assert_eq!(of_receipt(&facts, &time), Grounding::Grounded);
    }
}
