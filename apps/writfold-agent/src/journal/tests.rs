//! The journal file: every event kind reads back as written, a torn last
//! line is left out, a damaged line makes the history unknown, and a
//! failed write refuses every later intent.
mod children;
mod stated;
use super::*;
use children::chose;
use stated::{stated, usage};
use writfold_core::{extent::Lines, guard::Decision, native::approval::Standing};
use writfold_harness::event::Mode;
use writfold_harness::question::Choice;
use writfold_harness::standings::{Reach, Server, Standings};
use writfold_harness::{
    event::{Answer, Used, Wanted},
    id::{AgentId, Consult, RequestId},
    site::{Injection, Parts, Site, Verdict},
    tool::{Coverage, Kind, Outcome, Receipt, Status},
};

type TestResult = Result<(), String>;

fn scratch(name: &str) -> Result<(writfold_runtime::testdir::Dir, PathBuf), String> {
    let dir = writfold_runtime::testdir::Dir::new("journal").map_err(|e| e.to_string())?;
    let at = dir.join(name);
    Ok((dir, at))
}

fn opened(at: &Path) -> Result<(FileJournal, Option<Read>), String> {
    FileJournal::open(at).map_err(|why| why.to_string())
}

fn batch(agent: AgentId) -> Event {
    let wanted = |tool: &str, kind, subject: &str, args: &str| {
        let named = writfold_harness::event::Named {
            tool: tool.into(),
            kind,
            subject: subject.into(),
            args: args.into(),
        };
        Wanted::recorded(named, Default::default())
    };
    Event::ModelCalls {
        agent,
        calls: vec![
            wanted("read", Kind::Read, "a.rs", ""),
            wanted("spawn", Kind::Spawn, "reviewer", "review it"),
            // The host found it needs the network: journaled, so a replay
            // classifies it as the live session did (#456).
            {
                let mut fetches = wanted("kb", Kind::Kb, "gate run fetches", "");
                fetches.net = true;
                fetches
            },
        ],
    }
}

/// A partial read's outcome, with every field set.
fn partial_outcome() -> Outcome {
    Outcome {
        did: Vec::new(),
        status: Status::Ok,
        text: "fn main() {}\n".into(),
        receipt: Receipt {
            record: Some("ledger:read src/main.rs".into()),
            source: Some("src/main.rs@4f2a91c#L1-L1".into()),
            coverage: Coverage::Partial { left: 3 },
            lines: Some(Lines {
                first: 1,
                returned: 1,
                total: 4,
            }),
        },
    }
}

/// The operator's answers, each with the digest of the call it named.
fn loaded() -> Event {
    Event::Loaded {
        skill: "rust".into(),
        text: "Borrow.\n".into(),
    }
}

fn answers() -> Vec<Event> {
    vec![
        Event::OperatorAnswer {
            request: RequestId(3),
            answer: Answer::Session,
            words: 2,
            said: Some("use git stash".into()),
            folders: true,
            digest: "sha256:aa".into(),
        },
        Event::OperatorAnswer {
            request: RequestId(4),
            answer: Answer::Refuse,
            words: 0,
            said: None,
            folders: false,
            digest: "sha256:bb".into(),
        },
    ]
}

fn configured() -> Event {
    Event::Configure(Box::new(writfold_harness::event::Setup {
        standings: Standings {
            web_operator: vec!["https://example.org".into()],
            web_project: Some(vec!["https://example.org".into()]),
            servers: vec![Server {
                name: "fake".into(),
                command: vec!["python3".into(), "x.py".into()],
            }],
            never_outside: vec![vec!["git".into(), "push".into()]],
            modes: Default::default(),
            ask_wait_s: Some(30),
            ..Standings::default().says(&[(Reach::Network, Standing::Off)])
        },
        own_trees: true,
        no_operator: true,
    }))
}

fn way_out() -> Vec<Event> {
    vec![
        Event::WayOut {
            question: writfold_harness::question::Question {
                text: "attempts do not reconcile: attempt a-1".into(),
                options: vec![
                    ("abandon the attempt".into(), "record it as failed".into()),
                    ("leave it open".into(), "changes stay refused".into()),
                ],
                many: false,
                typed: false,
                grant: false,
            },
        },
        Event::Settled {
            text: "attempt a-1 recorded as failed and closed; nothing was run".into(),
        },
    ]
}

fn parts() -> Parts {
    Parts {
        rule: Some("guidelines-first".into()),
        owes: None,
        file: Some(".writfold/guards/guidelines-first.toml".into()),
        deny: false,
        times: 2,
        carried: true,
        brought: vec![Some("settle 1f".into()), None],
    }
}

fn every_kind() -> Vec<Event> {
    let agent = AgentId(2);
    let outcome = partial_outcome();
    vec![
        Event::Tick { now_ms: 17 },
        Event::Prompt {
            agent,
            text: "go \"now\"".into(),
        },
        Event::Verdict {
            agent,
            site: Site::PreTool,
            consult: Consult(9),
            call: Some(CallId(4)),
            verdict: Verdict {
                decision: Decision::Deny,
                reason: "owes a read".into(),
                fix: Some("read docs/rust.md".into()),
                injected: vec![Injection {
                    source: "skill:rust".into(),
                    text: "…".into(),
                    required: true,
                }],
                record: None,
                parts: Some(Box::new(parts())),
            },
        },
        Event::ModelText {
            agent,
            text: "ok".into(),
        },
        Event::ModelCall {
            agent,
            tool: "read".into(),
            kind: Kind::Read,
            subject: "src/main.rs".into(),
            args: "L1".into(),
        },
        batch(agent),
        usage(agent),
        stated(agent),
        loaded(),
        Event::ModelFailed {
            agent,
            reason: "the stream ended early".into(),
        },
        Event::ModelDone { agent },
        Event::ToolOutput {
            call: CallId(4),
            chunk: "x".into(),
        },
        Event::ToolReturned {
            call: CallId(4),
            outcome,
        },
        configured(),
        Event::Mode(writfold_harness::event::Mode::Confirm),
        Event::Mode(writfold_harness::event::Mode::Auto),
        Event::Revoke { approval: 1 },
        // The mode only: no key, token or account (RFC harness-login).
        Event::AuthChanged {
            mode: writfold_harness::event::AuthMode::ApiKey,
        },
        Event::AuthChanged {
            mode: writfold_harness::event::AuthMode::Chatgpt,
        },
        Event::AuthChanged {
            mode: writfold_harness::event::AuthMode::SignedOut,
        },
        Event::Resumed,
        Event::Uncertain(writfold_harness::event::Count::Carried),
        Event::Uncertain(writfold_harness::event::Count::Dismissed),
    ]
    .into_iter()
    .chain(answers())
    .chain(session_events())
    .collect()
}

/// The instruction files a session was given (#846).
fn told() -> Event {
    Event::Instructions(writfold_harness::instructions::Told {
        files: vec![writfold_harness::instructions::File {
            name: "AGENTS.md@4f2a91c".into(),
            yours: false,
            bytes: 12,
            digest: "sha256:ab".into(),
        }],
        skipped: vec![("CLAUDE.md".into(), "it is \"beside\"".into())],
    })
}

/// The session's own sites (#466, #467).
fn session_events() -> Vec<Event> {
    vec![
        Event::OperatorChose {
            request: RequestId(5),
            choice: Choice::Picks(vec![1, 3]),
        },
        Event::OperatorChose {
            request: RequestId(6),
            choice: Choice::Typed("use 7 ms".into()),
        },
        Event::OperatorChose {
            request: RequestId(7),
            choice: Choice::Dismissed,
        },
        Event::Interrupt { agent: AgentId(2) },
        Event::Profiles(vec![writfold_harness::profile::Profile {
            id: "reviewer".into(),
            asks: writfold_harness::profile::grants_named(["read", "kb"]).unwrap_or(
                writfold_core::native::grants::Grants {
                    read: false,
                    write: false,
                    shell: false,
                    network: false,
                    kb: false,
                    gate: false,
                    plan: false,
                    skill: false,
                    spawn: false,
                    mail: false,
                    deliver: false,
                    publish: false,
                    commit: false,
                    ask: false,
                },
            ),
            fuel: Some(8),
            own: true,
            model: Some("small".into()),
            effort: None,
            askable: writfold_harness::profile::grants_named(["network"]),
            rows: vec![("agent:reviewer".into(), "Review only.\n\"quoted\"".into())].into(),
        }]),
        Event::Children(Box::new(children::told())),
        Event::SessionStart,
        told(),
        chose("gpt-6.2-sol", Some("high")),
        chose("m", None),
        Event::Rewind {
            agent: AgentId::MAIN,
            keep: 2,
        },
        Event::Rewound {
            agent: AgentId::MAIN,
            keep: 2,
            done: true,
        },
        Event::Rewound {
            agent: AgentId(1),
            keep: 0,
            done: false,
        },
        Event::Sealed {
            agent: AgentId(2),
            note: "# tree=own base=abc commit=def".into(),
        },
        Event::SessionEnd {
            how: Some(writfold_harness::turn::Ended::Unsettled),
        },
        Event::SessionEnd { how: None },
    ]
}

#[test]
fn every_event_reads_back_as_written() -> TestResult {
    let (_dir, at) = scratch("round")?;
    let mut journal = opened(&at)?.0;
    for event in every_kind() {
        journal.applied(&event)?;
    }
    let call = Call {
        net: false,
        shows: Vec::new(),
        commit: None,
        id: CallId(4),
        agent: AgentId(2),
        tool: "read".into(),
        kind: Kind::Read,
        subject: "src/main.rs".into(),
        args: String::new(),
    };
    journal.intent(&call, &writfold_harness::tool::Allowed::none())?;
    let read = read(&at)?.ok_or("no journal")?;
    assert_eq!(read.events, every_kind());
    assert_eq!(
        read.intents,
        [(CallId(4), "read".into(), "src/main.rs".into())]
    );
    assert!(!read.torn);
    Ok(())
}

#[test]
fn an_intent_names_the_mode_that_held_it_and_an_older_line_reads_as_before() -> TestResult {
    let call = Call {
        net: false,
        shows: Vec::new(),
        commit: None,
        id: CallId(4),
        agent: AgentId(2),
        tool: "edit".into(),
        kind: Kind::Write,
        subject: "src/main.rs".into(),
        args: String::new(),
    };
    let none = writfold_harness::tool::Allowed::none();
    let mut held = none.clone();
    held.unasked = vec![(Mode::Flow, Reach::Change), (Mode::Flow, Reach::Network)];
    let older = codec::intent(&call, &none);
    let newer = codec::intent(&call, &held);
    assert_eq!(older["intent"].get("held_by"), None);
    assert_eq!(newer["intent"]["held_by"], "flow");
    assert_eq!(
        newer["intent"]["held"],
        serde_json::json!(["change", "network"])
    );
    let (_dir, at) = scratch("held-by")?;
    std::fs::write(&at, format!("{older}\n{newer}\n")).map_err(|why| why.to_string())?;
    let read = read(&at)?.ok_or("no journal")?;
    let one = (CallId(4), "edit".into(), "src/main.rs".into());
    assert_eq!(read.intents, [one.clone(), one]);
    Ok(())
}

#[test]
fn a_way_out_and_a_reconciliation_read_back_as_written() -> TestResult {
    let (_dir, at) = scratch("wayout")?;
    let mut journal = opened(&at)?.0;
    for event in way_out() {
        journal.applied(&event)?;
    }
    append_reconciled(&at, CallId(7), "runs/r/gates/a-1.json")?;
    let read = read(&at)?.ok_or("no journal")?;
    assert_eq!(read.events, way_out());
    assert!(read.rows.iter().any(|row| matches!(
        row,
        Line::Reconciled { call, receipt } if *call == CallId(7) && receipt == "runs/r/gates/a-1.json"
    )));
    Ok(())
}

#[test]
fn a_torn_last_line_is_left_out_and_a_damaged_line_is_refused() -> TestResult {
    let (_dir, at) = scratch("torn")?;
    let good = codec::applied(&Event::Tick { now_ms: 1 }).to_string();
    std::fs::write(&at, format!("{good}\n{{\"intent\": {{\"call\"")).map_err(|e| e.to_string())?;
    let read = read(&at)?.ok_or("no journal")?;
    assert_eq!(read.events.len(), 1);
    assert!(read.intents.is_empty() && read.torn);
    std::fs::write(&at, format!("{{broken\n{good}\n")).map_err(|e| e.to_string())?;
    assert!(super::read(&at).is_err_and(|why| why.contains("line 1")));
    assert!(super::read(&scratch("absent")?.1)?.is_none());
    Ok(())
}

#[test]
fn after_a_failed_write_no_intent_is_accepted() -> TestResult {
    // Writes to /dev/full fail with no space left.
    let mut journal = FileJournal::over(
        (OpenOptions::new().append(true).open("/dev/full")).map_err(|e| e.to_string())?,
    );
    assert!(journal.applied(&Event::Tick { now_ms: 1 }).is_err());
    let call = Call {
        net: false,
        shows: Vec::new(),
        commit: None,
        id: CallId(1),
        agent: AgentId::MAIN,
        tool: "read".into(),
        kind: Kind::Read,
        subject: "a".into(),
        args: String::new(),
    };
    assert!(
        journal
            .intent(&call, &writfold_harness::tool::Allowed::none())
            .is_err_and(|why| why.contains("earlier write"))
    );
    Ok(())
}

#[test]
fn a_counted_event_reads_back_as_written() -> TestResult {
    let counted = Event::Counted {
        agent: AgentId(2),
        tally: writfold_harness::engine::report::Tally {
            calls: 3,
            reads: 1,
            edits: 0,
            runs: 1,
            refused: 1,
            uncertain: 0,
        },
    };
    let line = codec::applied(&counted).to_string();
    assert_eq!(decode::line(&line)?, decode::Line::Applied(counted));
    Ok(())
}

mod broke;
mod compaction;
mod open;
