//! The operator's way out of attempts that do not reconcile (#456): a
//! request in the decision box with the receipts found, and answers that
//! are journaled. Nothing it does ever runs a gate again.
use super::standing::Held;
use writfold_core::native::attempt::{self as kernel, Closed, Settle};
use writfold_harness::{event::View, id::CallId, question::Question};
use writfold_kb::gate::attempts as ledger;
use writfold_kb::workspace::Workspace;

const LEAVE: &str = "leave it open";
const ABANDON: &str = "abandon the attempt";
const FORGET: &str = "forget the unreadable lines";
const ACCEPT: &str = "accept the gap";

/// What an answer ended for good: the call's uncertainty, which the
/// journal and the view are told at once (#1542).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Ended {
    Reconciled { call: u64, receipt: String },
    Abandoned { call: u64 },
}

fn short(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

fn file_of(receipt: &str) -> &str {
    receipt.rsplit('/').next().unwrap_or(receipt)
}

/// Whether reconciling is on offer for an open attempt: the kernel's
/// `close`, which files only at exactly one candidate and no unreadable
/// line.
fn may_reconcile(open: &super::standing::Open) -> bool {
    kernel::close(Settle::Reconcile, (u64::from(open.exists), open.rivals)) == Closed::Filed
}

/// The request for what holds the session: the reason, the open attempt
/// and the receipts found, with the answers that settle it.
pub fn question(held: &Held) -> Option<Question> {
    let (reason, _) = held.words("");
    let mut options = Vec::new();
    match held {
        Held::Open(open) => {
            if may_reconcile(open) {
                options.push((
                    short(&format!("reconcile to {}", file_of(&open.receipt)), 60),
                    "close the attempt as that filing; nothing is run".to_owned(),
                ));
            }
            options.push((
                ABANDON.to_owned(),
                "record it as failed and close the line; nothing is run".to_owned(),
            ));
        }
        Held::Cut { .. } => options.push((
            FORGET.to_owned(),
            "the cut lines no longer count; nothing is run, and a call that was cut stays uncertain"
                .to_owned(),
        )),
        Held::Gap { .. } => options.push((
            ACCEPT.to_owned(),
            "the journal's gate calls with no line are accepted; nothing is run, and a call that \
             was cut stays uncertain"
                .to_owned(),
        )),
    }
    options.push((
        LEAVE.to_owned(),
        "calls that change something stay refused".to_owned(),
    ));
    Some(Question {
        text: short(&reason, 300),
        options,
        many: false,
        typed: false,
        grant: false,
        claim: false,
    })
}

/// Carry out the chosen answer for what holds the session now; one line
/// says what was done, and what it ended for good when it ended something.
/// A choice that no longer fits (the ledger moved) does nothing and says so.
pub fn settle(ws: &Workspace, session: &str, held: &Held, label: &str) -> (String, Option<Ended>) {
    let done = |result: Result<(), String>, text: String, ended: Option<Ended>| match result {
        Ok(()) => (text, ended),
        Err(why) => (format!("not settled: {why}"), None),
    };
    match held {
        Held::Open(open) if label.starts_with("reconcile to ") && may_reconcile(open) => done(
            ledger::resolve(ws, &open.run, &open.id, Some(&open.receipt)),
            format!(
                "attempt {} closed as the filing {}; nothing was run",
                open.id, open.receipt
            ),
            open.call.map(|call| Ended::Reconciled {
                call,
                receipt: open.receipt.clone(),
            }),
        ),
        Held::Open(open) if label == ABANDON => done(
            ledger::resolve(ws, &open.run, &open.id, None),
            format!(
                "attempt {} recorded as failed and closed; nothing was run",
                open.id
            ),
            open.call.map(|call| Ended::Abandoned { call }),
        ),
        Held::Cut { run, count } if label == FORGET => done(
            ledger::void(ws, run, *count),
            format!("{count} unreadable line(s) of run {run} forgotten; nothing was run"),
            None,
        ),
        Held::Gap { missing } if label == ACCEPT => done(
            ledger::forgive(ws, session, *missing),
            format!("{missing} gate call(s) accepted as having no line; nothing was run"),
            None,
        ),
        _ if label == LEAVE => (
            "attempts left open; calls that change something stay refused".into(),
            None,
        ),
        _ => (
            "not settled: the attempts changed since the request was shown; ask again".into(),
            None,
        ),
    }
}

/// Carry out the chosen answer, and tell the journal at once what it ended
/// for good: the ledger first, then the journal's own line, so that the
/// call is not uncertain from here on, in this sitting and at every later
/// resume (#1542). The view for the host says the same. When the journal
/// cannot be told, the line says so, and the next resume reads the ledger.
pub fn answer(ws: &Workspace, session: &str, held: &Held, label: &str) -> (String, Option<View>) {
    let (said, ended) = settle(ws, session, held, label);
    let (Some(ended), Some(repo)) = (ended, ws.repo.as_ref()) else {
        return (said, None);
    };
    let at = crate::journal::path(&repo.git_dir, session);
    let (told, view) = match ended {
        Ended::Reconciled { call, receipt } => (
            crate::journal::append_reconciled(&at, CallId(call), &receipt),
            View::Reconciled {
                call: CallId(call),
                receipt,
            },
        ),
        Ended::Abandoned { call } => (
            crate::journal::append_abandoned(&at, CallId(call)),
            View::Abandoned(CallId(call)),
        ),
    };
    match told {
        Ok(()) => (said, Some(view)),
        Err(why) => (
            format!(
                "{said}; the journal could not be told ({why}): the next resume reads it from the ledger"
            ),
            Some(view),
        ),
    }
}
