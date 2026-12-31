//! Per-agent transcript/ledger/result isolation (`#1838`) and typed operator
//! answer in a child's transcript (`#552`).
use super::super::*;
use super::step;
use crate::core_policy::CorePolicy;
use crate::journal::FileJournal;
use writfold_harness::{
    engine::Engine,
    event::{Event, Wanted},
    id::{AgentId, CallId},
    port::{Journal as _, Policy as _},
    question::{Choice, Question},
    site::{Site, Verdict},
    tool::{Call, Coverage, Kind, Outcome, Receipt, Status},
};

fn read_call(id: CallId, agent: AgentId, subject: &str) -> Call {
    Call {
        id,
        agent,
        tool: "read".into(),
        kind: Kind::Read,
        subject: subject.into(),
        args: String::new(),
        net: false,
        shows: Vec::new(),
        commit: None,
    }
}

fn ok_outcome(text: &str) -> Outcome {
    Outcome {
        pictures: Vec::new(),
        did: Vec::new(),
        status: Status::Ok,
        text: text.into(),
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Whole,
            lines: None,
        },
    }
}

fn run_sibling_calls_transcript(sibling_calls: usize) -> Result<String, String> {
    let (_guard, tree) = dir(&format!("byte-id-{sibling_calls}"))?;
    let at = tree.join("s.jsonl");
    let mut journal = FileJournal::open(&at).map_err(|w| w.to_string())?.0;
    let mut next_call: u64 = 1;
    let host = writfold_harness::tool::Allowed::host(Vec::new());
    for i in 0..sibling_calls {
        let id = CallId(next_call);
        next_call += 1;
        journal.intent(&read_call(id, AgentId(1), &format!("f{i}.rs")), &host)?;
        journal.applied(&Event::ToolReturned {
            call: id,
            outcome: ok_outcome("sib\n"),
        })?;
    }
    let c1_a = CallId(next_call);
    next_call += 1;
    journal.intent(&read_call(c1_a, AgentId(2), "target.rs"), &host)?;
    journal.applied(&Event::ToolReturned {
        call: c1_a,
        outcome: ok_outcome("fn target() {}\n"),
    })?;
    let mut deny = Verdict::pass();
    deny.decision = writfold_core::guard::Decision::Deny.into();
    deny.reason = "not allowed".into();
    journal.applied(&Event::Verdict {
        agent: AgentId(2),
        site: Site::PreTool,
        consult: writfold_harness::id::Consult(1),
        call: Some(CallId(next_call)),
        verdict: deny,
    })?;
    drop(journal);
    let read = crate::journal::read(&at)?.ok_or("no journal")?;
    crate::journal::transcript::of(&read.rows, AgentId(2)).ok_or_else(|| "no transcript".into())
}

#[test]
fn childs_transcript_and_ledger_ref_are_identical_regardless_of_sibling_calls() -> Result<(), String>
{
    let with_2 = run_sibling_calls_transcript(2)?;
    let with_20 = run_sibling_calls_transcript(20)?;
    assert_eq!(with_2, with_20);
    assert!(with_2.contains("ran: #1 read target.rs"), "{with_2}");
    assert!(with_2.contains("result: #1 ok: fn target() {}"), "{with_2}");
    assert!(
        with_2.contains("refused: #2 at pre-tool: not allowed"),
        "{with_2}"
    );

    let (_guard, root) = dir("per-agent-ledger")?;
    std::fs::create_dir_all(root.join("inventory/assets")).map_err(|e| e.to_string())?;
    let git = writfold_runtime::testdir::command("git")
        .arg("-C")
        .arg(&root)
        .args(["init", "-q"])
        .status()
        .map_err(|e| e.to_string())?;
    assert!(git.success());
    let mut policy = CorePolicy::open(&root, &root, "s-num", Some(1_800_000_000))?;
    policy.addressed(AgentId(1), Some(AgentId::MAIN), "main/c0");
    policy.addressed(AgentId(2), Some(AgentId::MAIN), "main/c1");
    let post = |policy: &mut CorePolicy, agent: u32, id: u64, subject: &str| {
        let c = read_call(CallId(id), AgentId(agent), subject);
        let out = ok_outcome("ok\n");
        policy.consult(writfold_harness::port::Asked {
            site: Site::PostTool,
            agent: AgentId(agent),
            call: Some(&c),
            outcome: Some(&out),
            said: None,
        })
    };
    for i in 1..=20 {
        let _ = post(&mut policy, 1, i, &format!("s{i}.rs"));
    }
    let v = post(&mut policy, 2, 21, "mine.rs");
    assert_eq!(v.record.as_deref(), Some("ledger:s-num#1"));
    let ledger_path =
        writfold_kb::guard::ledger::path(&policy.ws, "s-num").ok_or("no ledger path")?;
    let resolved = writfold_kb::guard::ledger::resolve_actor(&ledger_path, "main/c1", 1)
        .ok_or("actor record not found")?;
    assert!(resolved.subject.ends_with("mine.rs"), "{resolved:?}");

    let retained = Retained::in_git_dir(&root.join(".git"), "s-num");
    retained.record_call(AgentId(1), CallId(1), 1);
    retained.record_call(AgentId(2), CallId(21), 1);
    assert_eq!(retained.keep_for(AgentId(1), CallId(1), b"sib-1"), Some(1));
    assert_eq!(
        retained.keep_for(AgentId(2), CallId(21), b"mine-1"),
        Some(1)
    );
    assert_eq!(
        retained.get_for(AgentId(2), CallId(1)),
        Some(b"mine-1".to_vec())
    );
    assert_eq!(
        retained.get_for(AgentId(1), CallId(1)),
        Some(b"sib-1".to_vec())
    );
    Ok(())
}

#[test]
fn typed_answer_to_child_appears_in_childs_transcript() -> Result<(), String> {
    let (_guard, tree) = dir("typed-answer-transcript")?;
    let at = tree.join("s.jsonl");
    let mut journal = FileJournal::open(&at).map_err(|w| w.to_string())?.0;
    let mut engine = Engine::new().0;

    step(
        &mut engine,
        &mut journal,
        Event::Prompt {
            agent: AgentId::MAIN,
            text: "go".into(),
            blocks: Vec::new(),
        },
    )?;
    let (_, kids) = step(
        &mut engine,
        &mut journal,
        Event::ModelCalls {
            agent: AgentId::MAIN,
            calls: vec![Wanted::spawn(
                "tester".into(),
                r#"{"task":"check","askable":["ask"]}"#.into(),
            )],
        },
    )?;
    let kid = kids[0];
    let q = Question {
        text: "Which path?".into(),
        options: vec![
            ("fast".into(), "fast".into()),
            ("safe".into(), "safe".into()),
        ],
        many: false,
        typed: true,
        grant: false,
        claim: false,
    };
    step(
        &mut engine,
        &mut journal,
        Event::ModelCall {
            agent: kid,
            tool: "ask".into(),
            kind: Kind::Ask,
            subject: q.text.clone(),
            args: q.encode(),
        },
    )?;
    let req = engine.waiting()[0];
    step(
        &mut engine,
        &mut journal,
        Event::OperatorChose {
            request: req,
            choice: Choice::Typed("pick the fast path".into()),
        },
    )?;
    drop(journal);

    let read = crate::journal::read(&at)?.ok_or("no journal")?;
    let transcript = crate::journal::transcript::of(&read.rows, kid).ok_or("no transcript")?;
    assert!(
        transcript.contains("answered by the operator, who wrote: pick the fast path"),
        "{transcript}"
    );
    Ok(())
}
