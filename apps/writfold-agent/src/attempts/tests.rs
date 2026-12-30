use super::*;
use crate::journal::Read;
use serde_json::json;
use writfold_harness::{
    engine::report::{How, Release},
    event::{Count, Event},
    id::{AgentId, CallId},
    port::Journal as _,
    tool::{Allowed, Call, Kind, Outcome, Receipt, Status},
};

const SESSION: &str = "s1";

struct World {
    ws: Workspace,
    _dir: writfold_runtime::testdir::Dir,
}

fn world(name: &str) -> World {
    let dir = writfold_runtime::testdir::Dir::new(&format!("attempts-{name}"))
        .unwrap_or_else(|_| std::process::abort());
    let root = dir.to_path_buf();
    std::fs::create_dir_all(root.join(".git")).unwrap_or_default();
    let ws = Workspace {
        root: root.clone(),
        repo: Some(writfold_kb::workspace::Repo {
            work_tree: root.clone(),
            git_dir: root.join(".git"),
            prefix: String::new(),
        }),
        seat: writfold_kb::seat::Seat::default(),
        hook: false,
        look: Default::default(),
        made: Default::default(),
        secret_bypass: writfold_kb::workspace::SecretBypass::None,
    };
    World { ws, _dir: dir }
}

impl World {
    fn ledger(&self, run: &str, lines: &[serde_json::Value]) {
        let dir = self.ws.root.join(".git/writfold/attempts");
        std::fs::create_dir_all(&dir).unwrap_or_default();
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        std::fs::write(dir.join(format!("{run}.jsonl")), text).unwrap_or_default();
    }

    fn receipt(&self, path: &str) {
        let at = self.ws.root.join(path);
        std::fs::create_dir_all(at.parent().unwrap_or(&self.ws.root)).unwrap_or_default();
        std::fs::write(at, "{}").unwrap_or_default();
    }
}

fn attempt(id: &str, call: u64) -> serde_json::Value {
    json!({"attempt": id, "gate": "unit", "repo": "r", "pid": 1,
           "by": format!("{SESSION}:{call}"), "receipt": format!("runs/r1/gates/{id}.json")})
}

fn outcome(text: &str) -> Outcome {
    Outcome {
        pictures: Vec::new(),
        did: Vec::new(),
        status: Status::Ok,
        text: text.to_owned(),
        receipt: Receipt {
            record: None,
            source: None,
            coverage: writfold_harness::tool::Coverage::Unknown,
            lines: None,
        },
    }
}

/// How a gate call stands in the journal.
#[derive(Clone, Copy)]
enum End<'a> {
    /// Its result is in the journal.
    Returned(&'a str),
    /// The process was killed while it ran, and the session was resumed.
    Cut,
    /// Begun after the last resume, with no result yet.
    Running,
}

impl World {
    /// The session's journal with `calls`, each a `kb gate run unit`,
    /// written by the journal's own writer in the order the program writes
    /// and read back; a journal with nothing in it when that fails.
    fn journal(&self, calls: &[(u64, End<'_>)]) -> Read {
        self.written(calls).unwrap_or_default()
    }

    fn at(&self) -> std::path::PathBuf {
        crate::journal::path(&self.ws.root.join(".git"), SESSION)
    }

    fn written(&self, calls: &[(u64, End<'_>)]) -> Result<Read, String> {
        let at = self.at();
        std::fs::remove_file(&at).unwrap_or_default();
        let (mut journal, _) = crate::journal::FileJournal::open(&at).map_err(|e| e.to_string())?;
        let intent = |journal: &mut crate::journal::FileJournal, id: u64| {
            let call = Call {
                net: false,
                shows: Vec::new(),
                commit: None,
                id: CallId(id),
                agent: AgentId::MAIN,
                tool: "kb".into(),
                kind: Kind::Kb,
                subject: "gate run unit".into(),
                args: String::new(),
            };
            journal.intent(&call, &Allowed::host(Vec::new()))
        };
        let mut cut = Vec::new();
        for (id, end) in calls {
            match end {
                End::Running => continue,
                End::Cut => cut.push(CallId(*id)),
                End::Returned(_) => {}
            }
            intent(&mut journal, *id)?;
            if let End::Returned(text) = end {
                journal.applied(&Event::ToolReturned {
                    call: CallId(*id),
                    outcome: outcome(text),
                })?;
            }
        }
        if !cut.is_empty() {
            // What a resume writes: the interrupt that closes what was cut,
            // each call released as stopped, and its marker. No return.
            journal.applied(&Event::Interrupt {
                agent: AgentId::MAIN,
            })?;
            for call in cut {
                journal.released(&Release {
                    agent: AgentId::MAIN,
                    call,
                    kind: Kind::Kb,
                    how: How::Stopped,
                })?;
            }
            journal.applied(&Event::Uncertain(Count::Carried))?;
        }
        for (id, _) in (calls.iter()).filter(|(_, end)| matches!(end, End::Running)) {
            intent(&mut journal, *id)?;
        }
        drop(journal);
        crate::journal::read(&at)?.ok_or_else(|| "no journal".to_owned())
    }
}

const FILED: &str = "gate unit [pass] runs/r1/gates/a-1.json";

#[test]
fn a_gate_run_line_is_recognised() {
    assert!(is_gate_run("kb", "gate run unit --run r1"));
    assert!(!is_gate_run("kb", "gate status"));
    assert!(!is_gate_run("run", "gate run unit"));
}

#[test]
fn a_repo_that_predates_the_ledger_is_clean_without_gate_calls() {
    let w = world("clean");
    assert!(standing(&w.ws, SESSION, &w.journal(&[])).may_continue());
    // A gate call refused before it ran leaves no attempt and no filing.
    let refused = w.journal(&[(1, End::Returned("not run: no such gate"))]);
    assert!(standing(&w.ws, SESSION, &refused).may_continue());
}

#[test]
fn a_missing_ledger_is_a_gap_once_a_gate_call_filed_or_is_uncertain() {
    let w = world("missing");
    let filed = w.journal(&[(1, End::Returned(FILED))]);
    assert_eq!(
        standing(&w.ws, SESSION, &filed).held,
        vec![Held::Gap { missing: 1 }]
    );
    // A call the process was killed in: nothing holds it, and it was run.
    let cut = w.journal(&[(1, End::Cut)]);
    assert_eq!(
        standing(&w.ws, SESSION, &cut).held,
        vec![Held::Gap { missing: 1 }]
    );
    // One that may still be running is not counted yet.
    let running = w.journal(&[(1, End::Running)]);
    assert!(standing(&w.ws, SESSION, &running).may_continue());
}

#[test]
fn an_open_attempt_blocks_unless_its_call_is_still_running() {
    let w = world("open");
    w.ledger("r1", &[attempt("a-1", 1)]);
    let running = w.journal(&[(1, End::Running)]);
    assert!(standing(&w.ws, SESSION, &running).may_continue());
    let ended = w.journal(&[(1, End::Cut)]);
    let held = standing(&w.ws, SESSION, &ended).held;
    assert!(matches!(held.as_slice(), [Held::Open(open)] if open.id == "a-1" && !open.exists));
    // Of two open attempts, the one whose call was cut holds, and the one
    // whose call began after the resume does not (#1542).
    w.ledger("r1", &[attempt("a-1", 1), attempt("a-2", 2)]);
    let both = w.journal(&[(1, End::Cut), (2, End::Running)]);
    let held = standing(&w.ws, SESSION, &both).held;
    assert!(
        matches!(held.as_slice(), [Held::Open(open)] if open.id == "a-1"),
        "{held:?}"
    );
}

#[test]
fn another_sessions_open_attempt_does_not_block_this_one() {
    let w = world("other");
    let theirs = json!({"attempt": "a-9", "gate": "unit", "repo": "r", "by": "s2:4",
                        "receipt": "runs/r1/gates/a-9.json"});
    w.ledger("r1", &[theirs]);
    assert!(standing(&w.ws, SESSION, &w.journal(&[])).may_continue());
}

#[test]
fn fewer_attempts_than_the_journal_says_filed_blocks() {
    let w = world("behind");
    w.ledger(
        "r1",
        &[
            attempt("a-1", 1),
            json!({"closed": "a-1", "receipt": "runs/r1/gates/a-1.json"}),
        ],
    );
    let two = w.journal(&[(1, End::Returned(FILED)), (2, End::Returned(FILED))]);
    assert_eq!(
        standing(&w.ws, SESSION, &two).held,
        vec![Held::Gap { missing: 1 }]
    );
    // The operator's acceptance of the gap lets it go on.
    writfold_kb::gate::attempts::forgive(&w.ws, SESSION, 1).unwrap_or_default();
    assert!(standing(&w.ws, SESSION, &two).may_continue());
}

#[test]
fn a_cut_line_blocks_in_a_ledger_of_this_session_until_it_is_voided() {
    let w = world("cut");
    let dir = w.ws.root.join(".git/writfold/attempts");
    std::fs::create_dir_all(&dir).unwrap_or_default();
    let text = format!("{}\n{{\"closed\":\"a-1\",\"rec", attempt("a-1", 1));
    std::fs::write(dir.join("r1.jsonl"), text).unwrap_or_default();
    let ended = w.journal(&[(1, End::Cut)]);
    let held = standing(&w.ws, SESSION, &ended).held;
    assert!(held.iter().any(|h| matches!(h, Held::Cut { count: 1, .. })));
    assert!(held.iter().any(|h| matches!(h, Held::Open(_))));
}

#[test]
fn reconcile_names_the_one_receipt_and_closes_the_line() {
    let w = world("reconcile");
    w.ledger("r1", &[attempt("a-1", 7)]);
    w.receipt("runs/r1/gates/a-1.json");
    let done = reconcile(&w.ws, SESSION, &[CallId(7)]);
    assert_eq!(
        done,
        vec![Reconciled {
            call: CallId(7),
            receipt: "runs/r1/gates/a-1.json".to_owned()
        }]
    );
    let led = writfold_kb::gate::attempts::read(&w.ws, "r1");
    assert_eq!(led.open(), 0);
    assert_eq!(led.claimed(), vec!["runs/r1/gates/a-1.json"]);
}

#[test]
fn reconcile_leaves_a_call_uncertain_without_a_receipt_or_with_a_cut_line() {
    let w = world("stays");
    w.ledger("r1", &[attempt("a-1", 7)]);
    assert!(reconcile(&w.ws, SESSION, &[CallId(7)]).is_empty());
    // A call with no attempt of its own is not given another's receipt.
    w.receipt("runs/r1/gates/a-1.json");
    assert!(reconcile(&w.ws, SESSION, &[CallId(8)]).is_empty());
    let dir = w.ws.root.join(".git/writfold/attempts");
    let text = format!("{}\n{{\"clo", attempt("a-1", 7));
    std::fs::write(dir.join("r1.jsonl"), text).unwrap_or_default();
    assert!(reconcile(&w.ws, SESSION, &[CallId(7)]).is_empty());
}

fn held_open(w: &World, receipt_exists: bool) -> Held {
    w.ledger("r1", &[attempt("a-1", 1)]);
    if receipt_exists {
        w.receipt("runs/r1/gates/a-1.json");
    }
    let ended = w.journal(&[(1, End::Cut)]);
    standing(&w.ws, SESSION, &ended)
        .held
        .into_iter()
        .next()
        .unwrap_or(Held::Gap { missing: 0 })
}

fn labels(held: &Held) -> Vec<String> {
    way::question(held)
        .map(|q| q.options.into_iter().map(|(label, _)| label).collect())
        .unwrap_or_default()
}

#[test]
fn reconcile_is_on_offer_only_where_exactly_one_receipt_was_found() {
    let w = world("way-offer");
    let held = held_open(&w, true);
    assert_eq!(
        labels(&held),
        [
            "reconcile to a-1.json",
            "abandon the attempt",
            "leave it open"
        ]
    );
    let w = world("way-offer-none");
    let held = held_open(&w, false);
    assert_eq!(labels(&held), ["abandon the attempt", "leave it open"]);
    let text = way::question(&held).map(|q| q.text).unwrap_or_default();
    assert!(text.contains("was not found"), "{text}");
}

#[test]
fn reconciling_closes_the_attempt_as_the_filing_and_runs_nothing() {
    let w = world("way-reconcile");
    let held = held_open(&w, true);
    let (said, ended) = way::settle(&w.ws, SESSION, &held, "reconcile to a-1.json");
    assert!(said.contains("nothing was run"), "{said}");
    let receipt = "runs/r1/gates/a-1.json".to_owned();
    assert_eq!(ended, Some(way::Ended::Reconciled { call: 1, receipt }));
    let led = writfold_kb::gate::attempts::read(&w.ws, "r1");
    assert_eq!(
        (led.open(), led.claimed()),
        (0, vec!["runs/r1/gates/a-1.json"])
    );
}

#[test]
fn abandoning_records_the_attempt_as_failed_and_leaving_changes_nothing() {
    let w = world("way-abandon");
    let held = held_open(&w, false);
    let (said, ended) = way::settle(&w.ws, SESSION, &held, "leave it open");
    assert!(said.contains("stay refused") && ended.is_none(), "{said}");
    assert_eq!(writfold_kb::gate::attempts::read(&w.ws, "r1").open(), 1);
    // Reconciling is refused when no receipt exists, whatever the label.
    let (said, ended) = way::settle(&w.ws, SESSION, &held, "reconcile to a-1.json");
    assert!(said.contains("not settled") && ended.is_none(), "{said}");
    let (said, ended) = way::settle(&w.ws, SESSION, &held, "abandon the attempt");
    assert!(said.contains("recorded as failed"), "{said}");
    assert_eq!(ended, Some(way::Ended::Abandoned { call: 1 }));
    let led = writfold_kb::gate::attempts::read(&w.ws, "r1");
    assert_eq!(led.open(), 0);
    assert!(led.claimed().is_empty());
    // The line is closed: the session may go on.
    let ended = w.journal(&[(1, End::Cut)]);
    assert!(standing(&w.ws, SESSION, &ended).may_continue());
}

#[test]
fn a_gap_is_accepted_by_the_operator_and_not_before() {
    let w = world("way-gap");
    let filed = w.journal(&[(1, End::Returned(FILED))]);
    let held = standing(&w.ws, SESSION, &filed).held[0].clone();
    assert_eq!(labels(&held), ["accept the gap", "leave it open"]);
    let (_, ended) = way::settle(&w.ws, SESSION, &held, "accept the gap");
    // Nothing was learned about a call: none is ended by it.
    assert!(ended.is_none());
    assert!(standing(&w.ws, SESSION, &filed).may_continue());
}

#[test]
fn a_cut_call_a_resume_reconciled_is_done_and_counts_as_filed() {
    let w = world("settled");
    let closed = json!({"closed": "a-1", "receipt": "runs/r1/gates/a-1.json", "reconciled": true});
    w.ledger("r1", &[attempt("a-1", 1), closed]);
    w.journal(&[(1, End::Cut)]);
    crate::journal::append_reconciled(&w.at(), CallId(1), "runs/r1/gates/a-1.json")
        .unwrap_or_default();
    let read = crate::journal::read(&w.at())
        .ok()
        .flatten()
        .unwrap_or_default();
    assert_eq!(read.cut(), Vec::<CallId>::new());
    assert!(standing(&w.ws, SESSION, &read).may_continue());
    // It counts as filed: a ledger that holds no attempt of this session
    // for it is behind the journal.
    let theirs = json!({"attempt": "a-9", "gate": "unit", "repo": "r", "by": "s2:4",
                        "receipt": "runs/r1/gates/a-9.json"});
    w.ledger("r1", &[theirs]);
    assert_eq!(
        standing(&w.ws, SESSION, &read).held,
        vec![Held::Gap { missing: 1 }]
    );
}

mod answers;
