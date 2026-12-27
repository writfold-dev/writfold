//! Attempts at a gate, as the session sees them from outside its own
//! process (#456). Core's ledger (`writfold_kb::gate::attempts`) holds what
//! each `kb gate run` began and filed, tagged `<session>:<call>`; this file
//! compares it with the session's journal, with the proved kernels
//! `native::attempt::{found, close, may_continue}` deciding. Nothing here
//! runs a gate: reconciling names a receipt and closes a line.
mod standing;
#[cfg(test)]
mod tests;
pub mod way;

pub use standing::{Held, standing};
use std::path::Path;
use writfold_core::native::attempt::{self as kernel, Named};
use writfold_harness::id::CallId;
use writfold_kb::gate::attempts::{self as ledger, State};
use writfold_kb::workspace::Workspace;

pub use crate::journal::is_gate_run;

/// The tag Core's ledger carries for a call of this session.
pub fn tag(session: &str, call: u64) -> String {
    format!("{session}:{call}")
}

/// One uncertain gate call that the ledger settles.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Reconciled {
    pub call: CallId,
    /// The receipt, KB-root relative.
    pub receipt: String,
}

/// Reconcile the uncertain gate calls against the ledger (#456): a call
/// whose one tagged attempt filed a receipt that exists, with no ledger line
/// unreadable, is closed as that filing (never run again); any other stays
/// uncertain. Returns what was reconciled.
pub fn reconcile(ws: &Workspace, session: &str, uncertain: &[CallId]) -> Vec<Reconciled> {
    let ledgers = ledger::read_all(ws);
    let mut done = Vec::new();
    for call in uncertain {
        let mine = tag(session, call.0);
        let found: Vec<_> = ledgers
            .iter()
            .flat_map(|(run, led)| {
                (led.attempts.iter())
                    .filter(|a| a.by.as_deref() == Some(mine.as_str()))
                    .map(move |a| (run, led, a))
            })
            .filter(|(_, _, a)| filed(ws, a).is_some())
            .collect();
        let rivals = found.first().map_or(0, |(_, led, _)| led.cut());
        let count = u64::try_from(found.len()).unwrap_or(u64::MAX);
        if kernel::found(count, rivals) != Named::One {
            continue;
        }
        let Some((run, _, attempt)) = found.first() else {
            continue;
        };
        let Some(receipt) = filed(ws, attempt) else {
            continue;
        };
        if !matches!(attempt.state, State::Filed(_))
            && ledger::resolve(ws, run, &attempt.id, Some(&receipt)).is_err()
        {
            continue;
        }
        done.push(Reconciled {
            call: *call,
            receipt,
        });
    }
    done
}

/// The uncertain gate calls whose attempt the operator recorded as failed
/// (#1542): the call has attempts of its own in the ledger and each of
/// them is abandoned. The ledger is asked when the journal does not say it
/// yet, after a kill between the two.
pub fn abandoned(ws: &Workspace, session: &str, uncertain: &[CallId]) -> Vec<CallId> {
    let ledgers = ledger::read_all(ws);
    let given_up = |call: &&CallId| {
        let mine = tag(session, call.0);
        let mut states = (ledgers.iter())
            .flat_map(|(_, led)| led.attempts.iter())
            .filter(|attempt| attempt.by.as_deref() == Some(mine.as_str()))
            .map(|attempt| attempt.state == State::Abandoned)
            .peekable();
        states.peek().is_some() && states.all(|abandoned| abandoned)
    };
    uncertain.iter().filter(given_up).copied().collect()
}

/// The receipt an attempt filed, if there is one: the closing's, or the one
/// the attempt named when it exists in the KB.
fn filed(ws: &Workspace, attempt: &ledger::Attempt) -> Option<String> {
    let path = match &attempt.state {
        State::Filed(receipt) => receipt.clone(),
        State::Open => attempt.receipt.clone(),
        State::Abandoned => return None,
    };
    exists(&ws.root, &path).then_some(path)
}

pub(crate) fn exists(root: &Path, receipt: &str) -> bool {
    !receipt.is_empty()
        && !receipt.contains("..")
        && !receipt
            .rsplit('/')
            .next()
            .is_some_and(|n| n.starts_with('.'))
        && root.join(receipt).is_file()
}
