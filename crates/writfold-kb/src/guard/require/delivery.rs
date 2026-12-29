//! `delivery.ready[:<mode>]` (#475): every live delivery candidate of the
//! current run is ready, read through [`crate::runs::facts::read_deliveries`]
//! (#1394). The word is the universal [`writfold_core::account::every`].
use super::Owed;
use crate::runs::facts::{DeliveryFound, LiveCandidate};
use writfold_core::account::every;
use writfold_core::guard::Fact;

/// The requirement's fact for `mode` (every mode when `None`), with the
/// way to meet it.
pub(super) fn owed(found: Option<&DeliveryFound>, mode: Option<&str>) -> Owed {
    let Some(found) = found else {
        return Owed::of(Fact::Unmet, "no current KB run to hold a delivery".into());
    };
    // A candidate whose mode cannot be read might be of this one.
    let asked = |l: &&LiveCandidate| match (&l.mode, mode) {
        (_, None) => true,
        (Some(m), Some(want)) => m == want,
        (None, Some(_)) => true,
    };
    let counter = found
        .live
        .iter()
        .filter(asked)
        .find(|l| l.ready == Some(false));
    let unread = found.live.iter().filter(asked).any(|l| l.ready.is_none());
    let fact = every(found.listed && !unread, counter.is_some());
    let of = mode.map_or_else(String::new, |m| format!(" of mode {m}"));
    let text = match (fact, counter) {
        (Fact::Unknown, _) => format!(
            "cannot tell whether every delivery candidate{of} is ready: one could not be read or judged; next: writfold kb deliver status"
        ),
        (_, Some(c)) => format!(
            "delivery candidate {}{of} is not ready; next: writfold kb deliver check {}",
            c.id, c.id
        ),
        _ => String::new(),
    };
    Owed::of(fact, text)
}
