//! Step 2 (#1865) flow tests: torn stop + `/undo`, invalid in-memory edits,
//! full `compose` -> `read change:1` -> `merge` -> `/undo` cycle, and Confirm-mode box.
use super::compose_lean::{TestResult, compose_step, where_for};
use super::step2_propose::{
    make_fourteen_repo, merge_step, rename_script, settle_calls, snapshot_fourteen,
};
use crate::core_policy::CorePolicy;
use crate::session::tool_set;
use serde_json::json;
use std::path::Path;
use std::sync::Arc;
use writfold_core::native::approval::Mode;
use writfold_harness::drive::{Driver, Ports};
use writfold_harness::engine::Engine;
use writfold_harness::event::{Event, View};
use writfold_harness::id::AgentId;
use writfold_harness::mock::ScriptedModel;
use writfold_harness::port::ModelStep;
use writfold_harness::tool::{Kind, Status};

/// Acceptance test #2: a stop/fault between two files is reported as `change`
/// reports it, and `/undo` takes back what was written.
#[test]
fn stop_between_two_files_reports_torn_change_and_undo_restores_written() -> TestResult {
    let (_dir, kb) = make_fourteen_repo("torn")?;
    let before = snapshot_fourteen(&kb);
    let script = r#"
for p in ["src/f00.rs", "src/f01.rs", "src/f02.rs"]:
    txt = read(p)
    edit(p, before="parse_header(", after="read_header(")
"3 files"
"#;
    let (tools, _views, _) = settle_calls(
        &kb,
        "torn",
        Mode::Auto,
        |tools| {
            tools.merge.before_change_file = Some(Arc::new(|idx, _path| {
                if idx == 1 {
                    Err("stopped between files".into())
                } else {
                    Ok(())
                }
            }));
        },
        vec![
            vec![compose_step(script, 10)],
            vec![merge_step("change:1")],
            vec![ModelStep::Text("stopped".into()), ModelStep::Done],
        ],
    )?;
    assert!(std::fs::read_to_string(kb.join("src/f00.rs"))?.contains("read_header("));
    assert!(std::fs::read_to_string(kb.join("src/f01.rs"))?.contains("parse_header("));
    assert!(std::fs::read_to_string(kb.join("src/f02.rs"))?.contains("parse_header("));
    let call_check = tools.edit.undo_change(None)?;
    assert!(call_check.contains("src/f00.rs"), "{call_check}");
    assert_eq!(
        before,
        snapshot_fourteen(&kb),
        "/undo must restore every file written before the stop"
    );
    Ok(())
}

/// Torn failure message matches `change`'s exact wording.
#[test]
fn torn_merge_reports_exact_change_wording() -> TestResult {
    let (_dir, kb) = make_fourteen_repo("torn-msg")?;
    let script = r#"
edit("src/f00.rs", before="parse_header(", after="read_header(")
edit("src/f01.rs", before="parse_header(", after="read_header(")
"2"
"#;
    let (mut tools, _, _) = settle_calls(
        &kb,
        "torn-msg",
        Mode::Auto,
        |_| {},
        vec![
            vec![compose_step(script, 10)],
            vec![ModelStep::Text("ok".into()), ModelStep::Done],
        ],
    )?;
    tools.merge.before_change_file = Some(Arc::new(|idx, _| {
        if idx == 1 {
            Err("file moved mid-change".into())
        } else {
            Ok(())
        }
    }));
    let call = writfold_harness::tool::Call {
        id: writfold_harness::id::CallId(77),
        agent: AgentId::MAIN,
        tool: "merge".into(),
        kind: Kind::Write,
        subject: "change:1".into(),
        args: json!({"how": "change", "from": "change:1"}).to_string(),
        net: false,
        shows: Vec::new(),
        commit: None,
    };
    let out = crate::tools::done(&tools.merge, &call);
    assert_eq!(out.status, Status::Error);
    assert!(
        out.text
            .contains("changed 1 of 2 files, then stopped: src/f01.rs is not as you saw it")
            && out.text.contains("hold the new text: src/f00.rs")
            && out.text.contains("not changed: src/f01.rs"),
        "unexpected torn report: {}",
        out.text
    );
    Ok(())
}

fn journaled_compose_return(kb: &Path, name: &str, script: &str) -> TestResult<String> {
    let at = where_for(kb, &format!("{name}-j"));
    let mut policy = CorePolicy::open(kb, kb, &at.session, at.clock).map_err(|e| e.to_string())?;
    let t2 = tool_set(&at, &mut policy);
    let jp = kb.join(format!(".git/writfold/journal/session-{name}-j.jsonl"));
    let (mut j, _) = crate::journal::FileJournal::open(&jp).map_err(|e| e.to_string())?;
    let (mut engine, _) = Engine::new();
    let mut driver = Driver::default();
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            vec![compose_step(script, 10)],
            vec![ModelStep::Text("ok".into()), ModelStep::Done],
        ],
    );
    driver.push(Event::SessionStart);
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "bad".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &t2,
        journal: Some(&mut j),
    };
    let _ = driver.settle(&mut engine, &mut ports, 200);
    let read_j = crate::journal::read(&jp)
        .map_err(|e| e.to_string())?
        .ok_or("missing journal")?;
    read_j
        .events
        .iter()
        .find_map(|ev| match ev {
            Event::ToolReturned { outcome, .. } => Some(outcome.text.clone()),
            _ => None,
        })
        .ok_or_else(|| "missing ToolReturned".into())
}

/// In-memory edit errors (ambiguous `before`, two passes on same file, reserved
/// path) fail at their line, write nothing, and propose nothing.
#[test]
fn invalid_edits_in_script_propose_nothing_and_name_line() -> TestResult {
    let (_dir, kb) = make_fourteen_repo("bad-edit")?;
    std::fs::write(kb.join("src/dup.rs"), "dup()\ndup()\n")?;
    let cases = [
        (
            "ambiguous",
            "x = 1\nedit('src/dup.rs', before='dup()', after='one()')",
            "occurs 2 times",
        ),
        (
            "two-passes",
            "edit('src/f00.rs', before='parse_header', after='a')\nedit('src/f00.rs', before='a', after='b')",
            "two passes",
        ),
        (
            "reserved",
            "x = 1\nedit('.git/HEAD', write='ref: refs/heads/bad')",
            "reserved",
        ),
    ];
    for (name, script, needle) in cases {
        let (tools, _views, _) = settle_calls(
            &kb,
            name,
            Mode::Auto,
            |_| {},
            vec![
                vec![compose_step(script, 10)],
                vec![ModelStep::Text("ok".into()), ModelStep::Done],
            ],
        )?;
        assert!(
            tools.compose.proposals.get(1).is_none(),
            "{name}: failing script must propose nothing"
        );
        let returned = journaled_compose_return(&kb, name, script)?;
        assert!(
            returned.contains("line 2:")
                && returned.contains(needle)
                && returned.contains("nothing changed; nothing proposed"),
            "{name}: unexpected output: {returned}"
        );
    }
    Ok(())
}

/// Full cycle: `compose` (14 files) -> `read change:1` -> `merge {"from": "change:1"}`
/// (no box in Auto mode, double-apply refused) -> `/undo` restores all 14 files.
#[test]
fn compose_read_diff_merge_and_undo_full_cycle() -> TestResult {
    let (_dir, kb) = make_fourteen_repo("cycle")?;
    let before = snapshot_fourteen(&kb);
    let (tools, views, finished) = settle_calls(
        &kb,
        "cycle",
        Mode::Auto,
        |_| {},
        vec![
            vec![compose_step(rename_script(), 40)],
            vec![ModelStep::Call {
                tool: "read".into(),
                kind: Kind::Read,
                subject: "change:1".into(),
                args: String::new(),
            }],
            vec![merge_step("change:1")],
            vec![merge_step("change:1")],
            vec![ModelStep::Text("done".into()), ModelStep::Done],
        ],
    )?;
    assert!(
        !views.iter().any(|v| matches!(v, View::Asked { .. })),
        "Auto mode must not open a confirmation box for merge change:1"
    );
    assert_eq!(
        finished,
        vec![Status::Ok, Status::Ok, Status::Ok],
        "{finished:?}"
    );
    assert!(
        views
            .iter()
            .any(|v| matches!(v, View::Refused { reason, .. } if reason.contains("already taken"))),
        "second merge of consumed change:1 must be refused: {views:?}"
    );
    for i in 0..14 {
        let body = std::fs::read_to_string(kb.join(format!("src/f{i:02}.rs")))?;
        assert!(body.contains("read_header("), "f{i:02} not updated: {body}");
    }
    let restored = tools.edit.undo_change(None)?;
    assert!(restored.contains("14 files restored"), "{restored}");
    assert_eq!(before, snapshot_fourteen(&kb));
    Ok(())
}

/// Confirm mode raises the `merge · change:1, proposed by a script` confirmation box.
#[test]
fn confirm_mode_opens_proposal_confirmation_box() -> TestResult {
    let (_dir, kb) = make_fourteen_repo("confirm-box")?;
    let at = where_for(&kb, "confirm-box");
    let mut policy =
        CorePolicy::open(&kb, &kb, &at.session, at.clock).map_err(|e| e.to_string())?;
    let tools = tool_set(&at, &mut policy);
    let (mut engine, _) = Engine::new();
    engine = engine.with_digest(crate::digest::of);
    let mut driver = Driver::default();
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            vec![ModelStep::Call {
                tool: "compose".into(),
                kind: Kind::Read,
                subject: "rename parse_header".into(),
                args: json!({"script": rename_script(), "looks": 40, "why": "rename parse_header"})
                    .to_string(),
            }],
            vec![merge_step("change:1")],
            vec![ModelStep::Text("done".into()), ModelStep::Done],
        ],
    );
    driver.push(Event::Configure(Box::new(writfold_harness::event::Setup {
        standings: writfold_harness::standings::Standings::default(),
        own_trees: false,
        former_addresses: false,
        no_operator: false,
        requests: None,
        compact: None,
    })));
    driver.push(Event::SessionStart);
    driver.push(Event::Mode(Mode::Confirm));
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "rename".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    let views = driver.settle(&mut engine, &mut ports, 100);
    let prop_detail = views.iter().find_map(|v| match v {
        View::Asked { detail, .. } => detail.proposal().cloned(),
        _ => None,
    });
    let prop = prop_detail.ok_or("Confirm mode must raise View::Asked with ProposalDetail")?;
    assert_eq!(prop.id, "change:1");
    assert_eq!(prop.why.as_deref(), Some("rename parse_header"));
    assert_eq!(prop.looks, 16);
    assert_eq!(prop.files.len(), 14);
    assert_eq!(prop.total_places, 14);
    Ok(())
}
