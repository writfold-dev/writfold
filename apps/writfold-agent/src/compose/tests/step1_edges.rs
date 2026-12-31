//! Step 1 (#1864) edge-case tests: cut-off crash recovery, mutating `kb`
//! refusal with line number, look-limit stop wording, and oversized read error.
use super::compose_lean::{TestResult, compose_step, make_world, snapshot_tree, where_for};
use crate::core_policy::CorePolicy;
use crate::journal::{FileJournal, Line};
use crate::session::tool_set;
use serde_json::json;
use writfold_harness::drive::{Driver, Ports};
use writfold_harness::engine::Engine;
use writfold_harness::event::Event;
use writfold_harness::id::AgentId;
use writfold_harness::mock::ScriptedModel;
use writfold_harness::port::ModelStep;
use writfold_harness::tool::Kind;

/// Cut-off / crash recovery: a journal with an open `compose` intent and no
/// `ToolReturned` reports `"a script was cut off: nothing was changed"` on next start.
#[test]
fn cutoff_compose_reports_nothing_was_changed_on_next_start() -> TestResult {
    let (_dir, kb, _) = make_world("cutoff")?;
    let at = where_for(&kb, "s-cutoff");
    let mut policy =
        CorePolicy::open(&kb, &kb, &at.session, at.clock).map_err(|e| e.to_string())?;
    let journal_path = kb.join(".git/writfold/journal/session-s-cutoff.jsonl");
    {
        let (mut j, _) = FileJournal::open(&journal_path).map_err(|e| e.to_string())?;
        use writfold_harness::port::Journal;
        j.applied(&Event::SessionStart).map_err(|e| e.to_string())?;
        let call = writfold_harness::tool::Call {
            id: writfold_harness::id::CallId(1),
            agent: AgentId::MAIN,
            tool: "compose".into(),
            kind: Kind::Read,
            subject: "0 looks".into(),
            args: json!({"script": "1 + 1"}).to_string(),
            net: false,
            shows: Vec::new(),
            commit: None,
        };
        j.intent(
            &call,
            &writfold_harness::tool::Allowed::host(vec![writfold_harness::wants::Want::tree(
                writfold_harness::wants::Act::Read,
            )]),
        )
        .map_err(|e| e.to_string())?;
    }
    let mut driver = Driver::default();
    let mut model = ScriptedModel::default();
    let mut out = Vec::<u8>::new();
    let pics = crate::pictures::Pictures::default();
    let _ = crate::session::journaled(
        &mut policy,
        &pics,
        &at.session,
        &mut driver,
        (&mut model, &mut out, true),
    )?;
    let text = String::from_utf8_lossy(&out);
    assert!(
        text.contains("a script was cut off: nothing was changed"),
        "expected cut-off notice, got: {text}"
    );
    Ok(())
}

/// Failing script (`edit(...)` or mutating `kb(...)`) changes nothing and says so.
#[test]
fn failing_and_mutating_kb_scripts_change_nothing_and_report_line() -> TestResult {
    let (_dir, kb, _) = make_world("fail")?;
    let before = snapshot_tree(&kb);
    let at = where_for(&kb, "s-fail");
    let mut policy =
        CorePolicy::open(&kb, &kb, &at.session, at.clock).map_err(|e| e.to_string())?;
    let tools = tool_set(&at, &mut policy);
    let journal_path = kb.join(".git/writfold/journal/session-s-fail.jsonl");
    let (mut journal, _) = FileJournal::open(&journal_path).map_err(|e| e.to_string())?;
    let (mut engine, _) = Engine::new();
    engine = engine.with_digest(crate::digest::of);
    let mut driver = Driver::default();
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            vec![compose_step(
                "a = read('src/a.rs')\nkb('checkpoint --note bad')",
                10,
            )],
            vec![ModelStep::Text("ok".into()), ModelStep::Done],
        ],
    );
    driver.push(Event::SessionStart);
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "try write kb".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    let _ = driver.settle(&mut engine, &mut ports, 200);
    assert_eq!(before, snapshot_tree(&kb));
    let read_j = crate::journal::read(&journal_path)
        .map_err(|e| e.to_string())?
        .ok_or("missing journal")?;
    let text = read_j
        .events
        .iter()
        .find_map(|ev| match ev {
            Event::ToolReturned { outcome, .. } => Some(outcome.text.clone()),
            _ => None,
        })
        .ok_or("missing ToolReturned")?;
    assert!(text.contains("line 2:"), "{text}");
    assert!(text.contains("nothing changed"), "{text}");
    assert!(
        read_j.rows.iter().any(
            |row| matches!(row, Line::ComposeLook(l) if l.tool == "kb" && l.status == "error")
        ),
        "mutating kb look must be journaled as error"
    );
    Ok(())
}

/// Look limit stop and oversized read error: neither changes the tree, stop
/// says `stopped after K of at most M looks; nothing changed`, and an
/// oversized file returns an error rather than a silent cut.
#[test]
fn look_limit_stop_and_oversized_read_refusal_change_nothing() -> TestResult {
    let (_dir, kb, _) = make_world("stop-and-big")?;
    std::fs::write(kb.join("src/huge.txt"), "x".repeat(300_000))?;
    let before = snapshot_tree(&kb);
    let at = where_for(&kb, "s-stop-big");
    let mut policy =
        CorePolicy::open(&kb, &kb, &at.session, at.clock).map_err(|e| e.to_string())?;
    let tools = tool_set(&at, &mut policy);
    let journal_path = kb.join(".git/writfold/journal/session-s-stop-big.jsonl");
    let (mut journal, _) = FileJournal::open(&journal_path).map_err(|e| e.to_string())?;
    let (mut engine, _) = Engine::new();
    engine = engine.with_digest(crate::digest::of);
    let mut driver = Driver::default();
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            vec![compose_step(
                "a = read('src/a.rs')\nb = read('src/b.rs')\nlen(a) + len(b)",
                1,
            )],
            vec![compose_step("read('src/huge.txt')", 5)],
            vec![ModelStep::Text("done".into()), ModelStep::Done],
        ],
    );
    driver.push(Event::SessionStart);
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "bounds".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    let _ = driver.settle(&mut engine, &mut ports, 200);
    assert_eq!(before, snapshot_tree(&kb));
    let read_j = crate::journal::read(&journal_path)
        .map_err(|e| e.to_string())?
        .ok_or("missing journal")?;
    let outputs: Vec<String> = read_j
        .events
        .iter()
        .filter_map(|ev| match ev {
            Event::ToolReturned { outcome, .. } => Some(outcome.text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(outputs.len(), 2, "{outputs:?}");
    assert!(
        outputs[0].contains("stopped after 1 of at most 1 looks; nothing changed"),
        "{}",
        outputs[0]
    );
    assert!(
        outputs[1].contains("line 1:") && outputs[1].contains("nothing changed"),
        "{}",
        outputs[1]
    );
    Ok(())
}
