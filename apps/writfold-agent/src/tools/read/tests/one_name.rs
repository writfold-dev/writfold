//! End-to-end tests for `#1838` (one name = path, slugs, live+ended suffix
//! uniqueness, tree relation for mail & read, `agents:`).
mod isolation;

use super::*;
use crate::journal::FileJournal;
use writfold_harness::{
    engine::Engine,
    event::{Command, Event, Released, View, Wanted},
    id::AgentId,
    port::Journal as _,
    site::Verdict,
    tool::{Kind, Status},
};

pub(super) fn pass_all(
    engine: &mut Engine,
    journal: &mut FileJournal,
    mut cmds: Vec<Command>,
) -> Result<(Vec<Command>, Vec<AgentId>), String> {
    let mut kids = Vec::new();
    let mut last = Vec::new();
    loop {
        let (mut pending, mut counts) = (Vec::new(), Vec::new());
        for cmd in &cmds {
            match cmd {
                Command::Show(View::AgentAdded { agent, .. }) if !kids.contains(agent) => {
                    kids.push(*agent);
                }
                Command::Consult {
                    agent,
                    site,
                    consult,
                    call,
                    ..
                } => pending.push((*agent, *site, *consult, call.as_ref().map(|c| c.id))),
                Command::Count { agent } => counts.push(*agent),
                _ => {}
            }
        }
        last.extend(cmds);
        if pending.is_empty() && counts.is_empty() {
            return Ok((last, kids));
        }
        let mut next = Vec::new();
        for (agent, site, consult, call) in pending {
            let ev = Event::Verdict {
                agent,
                site,
                consult,
                call,
                verdict: Verdict::pass(),
            };
            journal.applied(&ev)?;
            next.extend(engine.step(ev));
        }
        for agent in counts {
            let ev = Event::Counted {
                agent,
                tally: Default::default(),
            };
            journal.applied(&ev)?;
            next.extend(engine.step(ev));
        }
        cmds = next;
    }
}

pub(super) fn step(
    engine: &mut Engine,
    journal: &mut FileJournal,
    ev: Event,
) -> Result<(Vec<Command>, Vec<AgentId>), String> {
    journal.applied(&ev)?;
    let cmds = engine.step(ev);
    pass_all(engine, journal, cmds)
}

pub(super) fn spawn_call(name: &str, task: &str) -> Wanted {
    Wanted::spawn(name.into(), serde_json::json!({ "task": task }).to_string())
}

fn result_text(cmds: &[Command]) -> String {
    cmds.iter()
        .filter_map(|c| match c {
            Command::Request { released, .. } => Some(released),
            _ => None,
        })
        .flatten()
        .filter_map(|r| match r {
            Released::Result { outcome, .. } => Some(outcome.text.as_str()),
            _ => None,
        })
        .collect()
}

fn finish_with_text(
    engine: &mut Engine,
    journal: &mut FileJournal,
    agent: AgentId,
    text: &str,
) -> Result<(), String> {
    step(
        engine,
        journal,
        Event::ModelText {
            agent,
            text: text.into(),
        },
    )?;
    step(engine, journal, Event::ModelDone { agent })?;
    Ok(())
}

#[test]
fn odd_names_refused_and_second_slug_gets_suffix_even_after_first_ends() -> Result<(), String> {
    let (_guard, tree) = dir("slugs-unique")?;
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

    for odd in [
        "a/b",
        "..",
        "main",
        "",
        "Upper",
        "0bad",
        "x#2",
        "a23456789012345678901234567890123",
    ] {
        let (done, kids) = step(
            &mut engine,
            &mut journal,
            Event::ModelCalls {
                agent: AgentId::MAIN,
                calls: vec![spawn_call(odd, "go")],
            },
        )?;
        assert!(kids.is_empty(), "odd name {odd:?} should not spawn");
        let text = result_text(&done);
        assert!(text.contains("lower-case"), "odd name {odd:?}: {text}");
    }

    let (_, kids1) = step(
        &mut engine,
        &mut journal,
        Event::ModelCalls {
            agent: AgentId::MAIN,
            calls: vec![spawn_call("c0", "first")],
        },
    )?;
    assert_eq!(
        writfold_harness::engine::address_of(&engine, kids1[0]),
        Some("main/c0")
    );
    step(
        &mut engine,
        &mut journal,
        Event::ModelDone { agent: kids1[0] },
    )?;

    let (_, kids2) = step(
        &mut engine,
        &mut journal,
        Event::ModelCalls {
            agent: AgentId::MAIN,
            calls: vec![spawn_call("c0", "second")],
        },
    )?;
    assert_eq!(
        writfold_harness::engine::address_of(&engine, kids2[0]),
        Some("main/c0#2")
    );
    assert_ne!(
        writfold_harness::engine::address_of(&engine, kids1[0]),
        writfold_harness::engine::address_of(&engine, kids2[0])
    );
    Ok(())
}

fn setup_tree(
    engine: &mut Engine,
    journal: &mut FileJournal,
) -> Result<(AgentId, AgentId, AgentId), String> {
    step(
        engine,
        journal,
        Event::Prompt {
            agent: AgentId::MAIN,
            text: "start".into(),
            blocks: Vec::new(),
        },
    )?;
    let (_, kids) = step(
        engine,
        journal,
        Event::ModelCalls {
            agent: AgentId::MAIN,
            calls: vec![spawn_call("c0", "task-c0"), spawn_call("c1", "task-c1")],
        },
    )?;
    let (c0, c1) = (kids[0], kids[1]);
    let (_, gkids) = step(
        engine,
        journal,
        Event::ModelCalls {
            agent: c0,
            calls: vec![spawn_call("grand", "task-grand")],
        },
    )?;
    Ok((c0, c1, gkids[0]))
}

#[test]
fn tree_relation_enforced_for_mail_read_agent_and_agents_list() -> Result<(), String> {
    let (_guard, tree) = dir("tree-rel")?;
    let retained = Retained::in_git_dir(&tree.join("git"), "s");
    let at = retained.journal.clone().ok_or("no journal")?;
    let mut journal = FileJournal::open(&at).map_err(|w| w.to_string())?.0;
    let mut engine = Engine::new().0;
    let (c0, c1, grand) = setup_tree(&mut engine, &mut journal)?;

    let (niece_res, _) = step(
        &mut engine,
        &mut journal,
        Event::ModelCall {
            agent: c1,
            tool: "mail".into(),
            kind: Kind::Mail,
            subject: "main/c0/grand".into(),
            args: "hi niece".into(),
        },
    )?;
    assert!(result_text(&niece_res).contains("no agent at main/c0/grand"));

    let (sib_res, _) = step(
        &mut engine,
        &mut journal,
        Event::ModelCall {
            agent: c1,
            tool: "mail".into(),
            kind: Kind::Mail,
            subject: "main/c0".into(),
            args: "hi sibling".into(),
        },
    )?;
    assert!(!result_text(&sib_res).contains("no agent at"));

    finish_with_text(&mut engine, &mut journal, grand, "grand-secret-internal")?;
    finish_with_text(&mut engine, &mut journal, c0, "c0-final-report")?;
    drop(journal);

    let read = Read {
        pictures: Default::default(),
        work: Default::default(),
        tree: tree.clone(),
        kb: tree.clone(),
        trees: Default::default(),
        seen: crate::seen::Seen::default(),
        retained,
        pins: Pins::default(),
    };
    let read_as = |who: AgentId, subject: &str| {
        let mut c = call(subject, "");
        c.agent = who;
        crate::tools::done(&read, &c)
    };

    let owner = read_as(AgentId::MAIN, "agent:main/c0");
    assert_eq!(owner.status, Status::Ok, "{}", owner.text);
    assert!(owner.text.contains("asked: spawn grand"));
    assert!(owner.text.contains("c0-final-report"));

    let sib = read_as(c1, "agent:main/c0");
    assert_eq!(sib.status, Status::Ok, "{}", sib.text);
    assert!(sib.text.contains("c0-final-report"), "{}", sib.text);
    assert!(!sib.text.contains("asked: spawn grand"), "{}", sib.text);

    let child_reads_owner = read_as(c1, "agent:main");
    assert_eq!(child_reads_owner.status, Status::Error);
    assert!(child_reads_owner.text.contains("no agent at main"));
    let aunt_reads_niece = read_as(c1, "agent:main/c0/grand");
    assert_eq!(aunt_reads_niece.status, Status::Error);
    assert!(aunt_reads_niece.text.contains("no agent at main/c0/grand"));

    let list = read_as(c1, "agents:");
    assert_eq!(list.status, Status::Ok, "{}", list.text);
    assert!(
        list.text.contains("main/c0\tsibling\trests"),
        "{}",
        list.text
    );
    assert!(list.text.contains("# visible=1 hidden=2"), "{}", list.text);
    assert!(!list.text.contains("main/c0/grand"), "{}", list.text);
    Ok(())
}
