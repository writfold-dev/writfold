//! Whether the session may go on, from Core's ledger and its own journal.
use super::{exists, is_gate_run};
use crate::journal::Read;
use std::collections::BTreeSet;
use writfold_core::native::attempt as kernel;
use writfold_harness::event::Event;
use writfold_kb::gate::attempts::{self as ledger, State};
use writfold_kb::workspace::Workspace;

/// One attempt of this session that has no filing and no closing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Open {
    pub run: String,
    pub id: String,
    pub gate: String,
    /// The receipt the attempt named, KB-root relative.
    pub receipt: String,
    /// The named receipt is in the KB: the attempt filed it.
    pub exists: bool,
    /// The call that asked, when its tag names one.
    pub call: Option<u64>,
    /// Unreadable lines of the attempt's ledger.
    pub rivals: u64,
}

/// What stops the session, and what the operator can do about it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Held {
    /// An attempt with no filing.
    Open(Open),
    /// Lines of a run's ledger that could not be read.
    Cut { run: String, count: u64 },
    /// The ledger holds fewer attempts than the journal says filed, or
    /// none at all while the journal records a gate call.
    Gap { missing: u64 },
}

impl Held {
    /// The reason, in Core's words, and the one next step: the operator's
    /// answer, with the command that opens `session` at a terminal for a
    /// sitting that has no operator (#1542).
    pub fn words(&self, session: &str) -> (String, String) {
        let next = format!(
            "send reads, searches and read-only kb verbs, or ask; the operator settles it with \
             the request in the box; with no operator, open the session at a terminal and answer \
             it there: writfold --resume {session}, then /settle"
        );
        let reason = match self {
            Held::Open(open) => format!(
                "attempts do not reconcile: attempt {} of gate {}{} (run {}) was begun and has no filing; receipt {} {}",
                open.id,
                open.gate,
                open.call
                    .map(|call| format!(", call {call}"))
                    .unwrap_or_default(),
                open.run,
                open.receipt,
                if open.exists {
                    "exists"
                } else {
                    "was not found"
                }
            ),
            Held::Cut { run, count } => format!(
                "attempts do not reconcile: {count} line(s) of run {run}'s attempt ledger cannot be read"
            ),
            Held::Gap { missing } => format!(
                "attempts do not reconcile: the journal records {missing} gate call(s) the attempt ledger does not hold"
            ),
        };
        (reason, next)
    }

    /// The call whose attempt this is, when it names one.
    pub fn call(&self) -> Option<u64> {
        match self {
            Held::Open(open) => open.call,
            Held::Cut { .. } | Held::Gap { .. } => None,
        }
    }

    /// What `open` says, once, when it goes on over what holds: what
    /// happened, and the word that answers it.
    pub fn in_open(&self) -> String {
        format!("{}; open went on; /settle answers it", self.happened())
    }

    /// What happened, for a person to read.
    pub fn happened(&self) -> String {
        match self {
            Held::Open(open) => match open.call {
                Some(call) => format!(
                    "call {call} (gate {}) was cut off and nobody knows how it ended",
                    open.gate
                ),
                None => format!(
                    "a run of gate {} was cut off and nobody knows how it ended",
                    open.gate
                ),
            },
            Held::Cut { run, count } => {
                format!("{count} line(s) of run {run}'s record of gate runs cannot be read")
            }
            Held::Gap { missing } => {
                format!("{missing} gate call(s) were cut off and the record of their runs is gone")
            }
        }
    }

    /// What holds, as one word: what was said once is not said again.
    pub fn key(&self) -> String {
        match self {
            Held::Open(open) => format!("open {}", open.id),
            Held::Cut { run, .. } => format!("cut {run}"),
            Held::Gap { .. } => "gap".to_owned(),
        }
    }
}

/// The session's attempts as they stand.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Standing {
    pub held: Vec<Held>,
}

impl Standing {
    pub fn may_continue(&self) -> bool {
        self.held.is_empty()
    }
}

/// What the journal says of the session's gate calls. Each is one of five:
/// returned (filed, when its return names a receipt), reconciled to a
/// receipt (filed), abandoned by the operator, cut, or still running.
#[derive(Default)]
struct Calls {
    /// Gate calls with no return that this process may still be running:
    /// their intent lies after the last resume.
    running: BTreeSet<u64>,
    /// Gate calls that returned with a receipt, or that a resume reconciled
    /// to one.
    filed: u64,
    /// Gate calls that were cut and that nothing settled (#1542): their
    /// intent lies before the last resume, and they never get a return.
    /// And the ones the operator abandoned: an attempt and no filing.
    uncertain: u64,
}

fn calls(read: &Read) -> Calls {
    let gate: BTreeSet<u64> = (read.intents.iter())
        .filter(|(_, tool, subject)| is_gate_run(tool, subject))
        .map(|(call, ..)| call.0)
        .collect();
    let mut out = Calls {
        running: gate.clone(),
        ..Calls::default()
    };
    for event in &read.events {
        let Event::ToolReturned { call, outcome } = event else {
            continue;
        };
        if !out.running.remove(&call.0) {
            continue;
        }
        if outcome.text.contains("/gates/") && outcome.text.contains(".json") {
            out.filed += 1;
        }
    }
    for (call, _) in read.settled() {
        if out.running.remove(&call.0) {
            out.filed += 1;
        }
    }
    for call in read.cut().into_iter().chain(read.given_up()) {
        if out.running.remove(&call.0) {
            out.uncertain += 1;
        }
    }
    out
}

/// Compare the ledger with the journal. A missing ledger is a gap only when
/// the journal records a gate call; an attempt whose call is still running
/// in this process is not open, and one whose call was cut is; unreadable
/// lines count only in a ledger that holds this session's attempts.
pub fn standing(ws: &Workspace, session: &str, read: &Read) -> Standing {
    let journal = calls(read);
    let ledgers = ledger::read_all(ws);
    let mine = |by: &Option<String>| {
        by.as_deref()
            .and_then(|by| by.strip_prefix(session))
            .and_then(|rest| rest.strip_prefix(':'))
            .and_then(|call| call.parse::<u64>().ok())
    };
    let mut held = Vec::new();
    let mut attempts = 0u64;
    for (run, led) in &ledgers {
        let ours: Vec<_> = (led.attempts.iter())
            .filter(|a| mine(&a.by).is_some())
            .collect();
        attempts = attempts.saturating_add(u64::try_from(ours.len()).unwrap_or(u64::MAX));
        attempts = attempts.saturating_add(led.gaps);
        if ours.is_empty() && led.gaps == 0 {
            continue;
        }
        for attempt in ours.iter().filter(|a| a.state == State::Open) {
            let call = mine(&attempt.by);
            if call.is_some_and(|call| journal.running.contains(&call)) {
                continue;
            }
            held.push(Held::Open(Open {
                run: run.clone(),
                id: attempt.id.clone(),
                gate: attempt.gate.clone(),
                receipt: attempt.receipt.clone(),
                exists: exists(&ws.root, &attempt.receipt),
                call,
                rivals: led.cut(),
            }));
        }
        if led.cut() > 0 {
            held.push(Held::Cut {
                run: run.clone(),
                count: led.cut(),
            });
        }
    }
    let present = !ledgers.is_empty();
    let open = u64::try_from(held.len()).unwrap_or(u64::MAX);
    let intents = journal.filed.saturating_add(journal.uncertain);
    if !kernel::may_continue(open, (present, attempts), (intents, journal.filed)) && held.is_empty()
    {
        held.push(Held::Gap {
            missing: if present {
                journal.filed.saturating_sub(attempts)
            } else {
                intents
            },
        });
    }
    Standing { held }
}
