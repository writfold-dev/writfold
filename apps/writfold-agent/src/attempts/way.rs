//! The operator's way out of attempts that do not reconcile (#456): a
//! request in the decision box with the receipts found, and answers that
//! are journaled. Nothing it does ever runs a gate again.
use super::standing::Held;
use writfold_core::native::attempt::{self as kernel, Closed, Settle};
use writfold_harness::question::Question;
use writfold_kb::gate::attempts as ledger;
use writfold_kb::workspace::Workspace;

const LEAVE: &str = "leave it open";
const ABANDON: &str = "abandon the attempt";
const FORGET: &str = "forget the unreadable lines";
const ACCEPT: &str = "accept the gap";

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
    let (reason, _) = held.words();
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
            "the cut lines no longer count; nothing is run".to_owned(),
        )),
        Held::Gap { .. } => options.push((
            ACCEPT.to_owned(),
            "the journal's gate calls with no line are accepted; nothing is run".to_owned(),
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
    })
}

/// Carry out the chosen answer for what holds the session now; one line
/// says what was done. A choice that no longer fits (the ledger moved) does
/// nothing and says so.
pub fn settle(ws: &Workspace, session: &str, held: &Held, label: &str) -> String {
    let done = |result: Result<(), String>, text: String| match result {
        Ok(()) => text,
        Err(why) => format!("not settled: {why}"),
    };
    match held {
        Held::Open(open) if label.starts_with("reconcile to ") && may_reconcile(open) => done(
            ledger::resolve(ws, &open.run, &open.id, Some(&open.receipt)),
            format!(
                "attempt {} closed as the filing {}; nothing was run",
                open.id, open.receipt
            ),
        ),
        Held::Open(open) if label == ABANDON => done(
            ledger::resolve(ws, &open.run, &open.id, None),
            format!(
                "attempt {} recorded as failed and closed; nothing was run",
                open.id
            ),
        ),
        Held::Cut { run, count } if label == FORGET => done(
            ledger::void(ws, run, *count),
            format!("{count} unreadable line(s) of run {run} forgotten; nothing was run"),
        ),
        Held::Gap { missing } if label == ACCEPT => done(
            ledger::forgive(ws, session, *missing),
            format!("{missing} gate call(s) accepted as having no line; nothing was run"),
        ),
        _ if label == LEAVE => {
            "attempts left open; calls that change something stay refused".into()
        }
        _ => "not settled: the attempts changed since the request was shown; ask again".into(),
    }
}
