//! What a mode held without asking (#1297): counted per mode and right, for
//! `/approvals`. It is a record and nothing reads it to decide: no question
//! and no refusal comes from it.
use super::super::{Engine, moded::named};
use crate::tool::Allowed;
use writfold_core::native::approval::Mode;

/// How many calls a mode let through for one right.
#[derive(Debug)]
pub(crate) struct Tally {
    mode: Mode,
    right: &'static str,
    calls: u64,
}

impl Engine {
    /// A call was dispatched holding `allowed`.
    pub(in crate::engine) fn count_unasked(&mut self, allowed: &Allowed) {
        for &(mode, right) in &allowed.unasked {
            let held = (self.unasked.iter_mut()).find(|t| t.mode == mode && t.right == right);
            match held {
                Some(tally) => tally.calls = tally.calls.saturating_add(1),
                None => self.unasked.push(Tally {
                    mode,
                    right,
                    calls: 1,
                }),
            }
        }
    }

    /// A line for each mode that held something, strictest mode first.
    pub(in crate::engine) fn unasked_rows(&self) -> Vec<String> {
        [Mode::Confirm, Mode::Auto, Mode::Flow, Mode::Open]
            .into_iter()
            .filter_map(|mode| {
                let counts: Vec<String> = (crate::standings::DECLARED.iter())
                    .filter_map(|reach| {
                        let mut held = self.unasked.iter();
                        held.find(|t| t.mode == mode && t.right == reach.name())
                    })
                    .map(|t| format!("{} {}", t.right, t.calls))
                    .collect();
                let listed = counts.join(", ");
                (!counts.is_empty()).then(|| format!("held by {}: {listed}", named(mode)))
            })
            .collect()
    }
}
