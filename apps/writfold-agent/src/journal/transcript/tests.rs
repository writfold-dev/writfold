use super::*;
use writfold_harness::{
    site::{Site, Verdict},
    tool::{Kind, Outcome, Receipt},
};

fn asked(agent: u32, subject: &str) -> Line {
    Line::Applied(Event::ModelCall {
        agent: AgentId(agent),
        tool: "read".into(),
        kind: Kind::Read,
        subject: subject.into(),
        args: "L1-L2".into(),
    })
}

fn intent(call: u64, agent: u32, subject: &str) -> Line {
    Line::Intent {
        call: CallId(call),
        agent: AgentId(agent),
        tool: "read".into(),
        subject: subject.into(),
        args: String::new(),
        held: Vec::new(),
    }
}

fn returned(call: u64, text: &str) -> Line {
    Line::Applied(Event::ToolReturned {
        call: CallId(call),
        outcome: Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text: text.into(),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: writfold_harness::tool::Coverage::Whole,
                lines: None,
            },
        },
    })
}

#[test]
fn an_unread_child_call_has_one_refusal_without_a_site_verdict() {
    let mut call = writfold_harness::event::Wanted::spawn("child".into(), "{}".into());
    call.unread = true;
    call.wants = Some(Err("spawn: missing task".into()));
    let lines = [Line::Applied(Event::ModelCalls {
        agent: AgentId(1),
        calls: vec![call],
    })];
    let text = of(&lines, AgentId(1)).unwrap_or_default();
    assert_eq!(
        text,
        "asked: spawn child {}\nrefused: spawn: missing task\n"
    );
    assert!(of(&lines, AgentId(2)).is_none());
}

#[test]
fn a_transcript_is_one_agents_rows_in_the_order_written() {
    let journal = [
        asked(1, "a.rs"),
        asked(2, "other.rs"),
        intent(7, 1, "a.rs"),
        intent(8, 2, "other.rs"),
        returned(8, "not this one\n"),
        returned(7, "fn a() {}\nfn b() {}\n"),
        Line::Applied(Event::ModelText {
            agent: AgentId(1),
            text: "two ".into(),
        }),
        Line::Applied(Event::ModelText {
            agent: AgentId(1),
            text: "functions\n".into(),
        }),
    ];
    let text = of(&journal, AgentId(1)).unwrap_or_default();
    assert_eq!(
        text,
        "asked: read a.rs L1-L2\nran: #1 read a.rs\nresult: #1 ok: fn a() {}\n  | fn b() {}\nsaid: two functions\n"
    );
    assert!(!text.contains("other.rs") && !text.contains("not this one"));
    assert_eq!(of(&journal, AgentId(9)), None);
}

#[test]
fn a_refusal_is_the_sites_own_words_and_a_long_result_says_what_it_left() {
    let mut deny = Verdict::pass();
    deny.decision = Decision::Deny.into();
    deny.reason = "no edits for a reviewer".into();
    let long = "x\n".repeat(SHOWN + 3);
    let journal = [
        Line::Applied(Event::Verdict {
            agent: AgentId(1),
            site: Site::PreTool,
            consult: writfold_harness::id::Consult(1),
            call: Some(CallId(3)),
            verdict: deny,
        }),
        intent(4, 1, "big"),
        returned(4, &long),
    ];
    let text = of(&journal, AgentId(1)).unwrap_or_default();
    assert!(text.starts_with("refused: #1 at pre-tool: no edits for a reviewer\n"));
    assert!(text.ends_with("  | [3 lines not shown]\n"), "{text}");
}

fn step_pass(engine: &mut Engine, journal: &mut Vec<Line>, event: Event) -> Option<CallId> {
    let mut queue = std::collections::VecDeque::from([event]);
    let mut call_id = None;
    while let Some(ev) = queue.pop_front() {
        let cmds = engine.step(ev.clone());
        journal.push(Line::Applied(ev));
        for cmd in cmds {
            if let Command::Consult {
                agent,
                site,
                consult,
                call,
                ..
            } = cmd
            {
                let id = call.map(|c| c.id);
                call_id = call_id.or(id);
                queue.push_back(Event::Verdict {
                    agent,
                    site,
                    consult,
                    call: id,
                    verdict: Verdict::pass(),
                });
            }
        }
    }
    call_id
}

#[test]
fn operator_multiline_mail_appears_with_all_lines_in_child_transcript() {
    let mut engine = Engine::new().0.with_digest(crate::digest::of);
    let mut journal = Vec::new();
    let spawn = writfold_harness::event::Wanted::spawn("reviewer".into(), "check".into());
    step_pass(
        &mut engine,
        &mut journal,
        Event::Prompt {
            agent: AgentId::MAIN,
            text: "check it".into(),
            blocks: Vec::new(),
        },
    );
    step_pass(
        &mut engine,
        &mut journal,
        Event::ModelCalls {
            agent: AgentId::MAIN,
            calls: vec![spawn],
        },
    );
    step_pass(
        &mut engine,
        &mut journal,
        Event::OperatorMail {
            from: writfold_harness::bus::Sender::Operator,
            to: AgentId(1),
            id: None,
            text: "line one\nline two\nline three".into(),
        },
    );
    let call = step_pass(
        &mut engine,
        &mut journal,
        Event::ModelCall {
            agent: AgentId(1),
            tool: "read".into(),
            kind: Kind::Read,
            subject: "a.rs".into(),
            args: String::new(),
        },
    );
    if let Some(call) = call {
        let Line::Applied(ret) = returned(call.0, "ok") else {
            return;
        };
        step_pass(&mut engine, &mut journal, ret);
    }
    let text = of(&journal, AgentId(1)).unwrap_or_default();
    assert!(
        text.contains("message from the operator: line one\n  | line two\n  | line three\n"),
        "3-line operator mail missing from child transcript:\n{text}"
    );
}
