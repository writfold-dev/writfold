//! Step 1 (#1864) adapter tests matching every case of
//! `docs/rfcs/2026-12-27-a-script-looks-and-proposes/Compose.lean`:
//! `record_runs`, `compose_runs`, `compose_changes_nothing`,
//! `compose_adds_no_authority`, zero credit (`Seen` / `saw:file.read:`),
//! `◆ Compose(N looks)` rendering, and zero-guest replay.
use crate::compose::worker::{WORKER_DISABLED, WORKER_TEST_LOCK};
use crate::core_policy::CorePolicy;
use crate::journal::FileJournal;
use crate::session::{Where, tool_set};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use writfold_core::native::approval::Mode;
use writfold_harness::drive::{Aside, Driver, Heard, Ports};
use writfold_harness::engine::Engine;
use writfold_harness::event::{Answer, Event, View};
use writfold_harness::id::AgentId;
use writfold_harness::mock::ScriptedModel;
use writfold_harness::port::ModelStep;
use writfold_harness::tool::Kind;
use writfold_harness_view::layout;
use writfold_harness_view::scene::Scene;
use writfold_runtime::testdir::Dir;

pub(super) type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

pub(super) fn make_world(name: &str) -> TestResult<(Dir, PathBuf, PathBuf)> {
    let dir = Dir::new(&format!("compose-lean-{name}"))?;
    let kb = dir.join("kb");
    let outside = dir.join("outside");
    for sub in ["inventory/assets", "src", ".writfold/rules"] {
        std::fs::create_dir_all(kb.join(sub))?;
    }
    std::fs::create_dir_all(&outside)?;
    std::fs::write(kb.join("src/a.rs"), "pub const A: u64 = 1;\n")?;
    std::fs::write(kb.join("src/b.rs"), "pub const B: u64 = 2;\n")?;
    std::fs::write(outside.join("secret.txt"), "outside-secret-data\n")?;
    for args in [
        &["init", "-q"][..],
        &["add", "-A"],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.invalid",
            "commit",
            "-qm",
            "seed",
        ],
    ] {
        let ok = writfold_runtime::testdir::command("git")
            .arg("-C")
            .arg(&kb)
            .args(args)
            .status()?
            .success();
        assert!(ok, "git {args:?} failed");
    }
    Ok((
        dir,
        std::fs::canonicalize(kb)?,
        std::fs::canonicalize(outside)?,
    ))
}

pub(super) fn where_for(kb: &Path, session: &str) -> Where {
    Where {
        kb: kb.to_path_buf(),
        run: String::new(),
        cwd: kb.to_path_buf(),
        session: session.to_owned(),
        clock: Some(1_700_000_000),
        instructions: false,
        work: Vec::new(),
        no_kept: true,
        mode: Some(Mode::Auto),
        settings: None,
    }
}

pub(super) fn compose_step(script: &str, looks: u64) -> ModelStep {
    ModelStep::Call {
        tool: "compose".into(),
        kind: Kind::Read,
        subject: "0 looks".into(),
        args: json!({"script": script, "looks": looks}).to_string(),
    }
}

pub(super) fn snapshot_tree(kb: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut map = BTreeMap::new();
    for rel in ["src/a.rs", "src/b.rs"] {
        let p = kb.join(rel);
        if let Ok(bytes) = std::fs::read(&p) {
            map.insert(p, bytes);
        }
    }
    map
}

fn assert_scene_and_zero_guest_replay(views: &[View], events: Vec<Event>) -> TestResult {
    let mut scene = Scene::default();
    for v in views {
        scene.apply(v);
    }
    let compose_block = scene
        .blocks
        .iter()
        .find(|b| b.head.starts_with("Compose("))
        .ok_or("missing Compose block in scene")?;
    assert_eq!(compose_block.head, "Compose(2 looks)");
    let room = writfold_harness_view::cells::Room {
        draw: writfold_harness_view::cells::Draw::Full,
        width: 80,
        measure: |_| 1,
    };
    let rendered = layout::lines(compose_block, room);
    assert!(
        rendered[0].text.starts_with("◆ Compose(2 looks)"),
        "{:?}",
        rendered[0].text
    );
    let (replayed_engine, replayed_cmds) = {
        let _worker_guard = WORKER_TEST_LOCK.write().ok();
        WORKER_DISABLED.store(true, Ordering::SeqCst);
        let out = writfold_harness::replay::replay(events);
        WORKER_DISABLED.store(false, Ordering::SeqCst);
        out
    };
    assert!(replayed_engine.applied() > 0);
    let mut replay_scene = Scene::default();
    for cmd in replayed_cmds {
        if let writfold_harness::event::Command::Show(v) = cmd {
            replay_scene.apply(&v);
        }
    }
    assert!(
        replay_scene
            .blocks
            .iter()
            .any(|b| b.head == "Compose(2 looks)")
    );
    Ok(())
}

/// `Compose.lean`: `record_runs`, `compose_runs`, `compose_changes_nothing`,
/// zero edit-view credit, zero `saw:file.read:` credit, and zero-guest replay.
#[test]
fn compose_lean_laws_and_zero_credit_hold_on_real_adapter() -> TestResult {
    let (_dir, kb, _) = make_world("laws")?;
    let before = snapshot_tree(&kb);
    let at = where_for(&kb, "s-laws");
    let mut policy =
        CorePolicy::open(&kb, &kb, &at.session, at.clock).map_err(|e| e.to_string())?;
    let tools = tool_set(&at, &mut policy);
    let journal_path = kb.join(".git/writfold/journal/session-s-laws.jsonl");
    let (mut journal, _) = FileJournal::open(&journal_path).map_err(|e| e.to_string())?;
    let (mut engine, _) = Engine::new();
    engine = engine.with_digest(crate::digest::of);
    let mut driver = Driver::default();
    let script = "a = read(\"src/a.rs\")\nhits = search(pattern=\"pub const\", path=\"src\")\n{\"a\": a.strip(), \"files\": [h.path for h in hits]}\n";
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            vec![compose_step(script, 10)],
            vec![ModelStep::Text("done".into()), ModelStep::Done],
        ],
    );
    driver.push(Event::SessionStart);
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "inspect".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    let views = driver.settle(&mut engine, &mut ports, 200);
    assert_eq!(before, snapshot_tree(&kb));
    let read_j = crate::journal::read(&journal_path)
        .map_err(|e| e.to_string())?
        .ok_or("missing journal")?;
    assert_eq!(read_j.compose_looks.len(), 2, "{:?}", read_j.compose_looks);
    assert_eq!(read_j.compose_looks[0].tool, "read");
    assert_eq!(read_j.compose_looks[0].digest.len(), 64);
    assert!(
        read_j
            .compose_looks
            .iter()
            .all(|l| matches!(l.tool.as_str(), "read" | "search" | "kb"))
    );
    let returned = read_j
        .events
        .iter()
        .find_map(|ev| match ev {
            Event::ToolReturned { outcome, .. } => Some(outcome.text.clone()),
            _ => None,
        })
        .ok_or("missing compose ToolReturned")?;
    assert!(
        returned.starts_with("compose: 2 looks, nothing changed\n  result: "),
        "{returned}"
    );
    assert!(
        returned.contains("what the script read is not in your view"),
        "{returned}"
    );
    assert_eq!(
        policy.seen.view(AgentId::MAIN, &kb.join("src/a.rs")),
        crate::seen::AgentView::None
    );
    let ledger_path =
        writfold_kb::guard::ledger::path(&policy.ws, &at.session).ok_or("missing ledger path")?;
    assert!(!std::fs::read_to_string(&ledger_path)?.contains("\"file.read\""));
    assert_scene_and_zero_guest_replay(&views, read_j.events)
}

fn pump_answering_asks(
    driver: &mut Driver,
    engine: &mut Engine,
    ports: &mut Ports<'_>,
    approve: bool,
) -> (bool, Vec<View>) {
    let asked_seen = std::cell::Cell::new(false);
    let pending_answer: std::cell::RefCell<Option<Event>> = std::cell::RefCell::new(None);
    let mut all_views: Vec<View> = Vec::new();
    for _ in 0..200 {
        let mut show = |vs: Vec<View>| {
            for v in &vs {
                if let View::Asked {
                    request, detail, ..
                } = v
                {
                    asked_seen.set(true);
                    *pending_answer.borrow_mut() = Some(Event::OperatorAnswer {
                        request: *request,
                        answer: if approve {
                            Answer::Once
                        } else {
                            Answer::Refuse
                        },
                        words: 0,
                        said: (!approve).then(|| "stay inside repo".into()),
                        folders: false,
                        digest: detail.digest.clone(),
                    });
                }
            }
            all_views.extend(vs);
        };
        let mut heard = |_due: Option<u64>| match pending_answer.borrow_mut().take() {
            Some(ev) => Heard::Event(ev),
            None => Heard::Woken,
        };
        let mut now = || 0_u64;
        let mut aside = Aside {
            heard: &mut heard,
            show: &mut show,
            wake: std::sync::Arc::new(|| {}),
            now: &mut now,
        };
        match driver.pump_beside(engine, ports, Some(&mut aside)) {
            Some(vs) => all_views.extend(vs),
            None => break,
        }
    }
    (asked_seen.get(), all_views)
}

fn run_outside_ask_case(approve: bool) -> TestResult {
    let (_dir, kb, outside) = make_world(if approve { "ask-yes" } else { "ask-no" })?;
    let secret = outside.join("secret.txt");
    let at = where_for(&kb, if approve { "s-ask-yes" } else { "s-ask-no" });
    let mut policy =
        CorePolicy::open(&kb, &kb, &at.session, at.clock).map_err(|e| e.to_string())?;
    let tools = tool_set(&at, &mut policy);
    let (mut engine, _) = Engine::new();
    engine = engine.with_digest(crate::digest::of);
    let mut driver = Driver::default();
    driver.push(Event::Configure(Box::new(writfold_harness::event::Setup {
        standings: writfold_harness::standings::Standings {
            operator: writfold_harness::standings::Words::default(),
            ..writfold_harness::standings::Standings::default()
        },
        own_trees: false,
        former_addresses: false,
        no_operator: false,
        requests: None,
        compact: None,
    })));
    let script = format!("read({:?})", secret.display().to_string());
    let mut model = ScriptedModel::default();
    model.script(
        AgentId::MAIN,
        vec![
            vec![compose_step(&script, 10)],
            vec![ModelStep::Text("handled".into()), ModelStep::Done],
        ],
    );
    driver.push(Event::SessionStart);
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "read outside".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    let (asked_seen, all_views) =
        pump_answering_asks(&mut driver, &mut engine, &mut ports, approve);
    assert!(
        asked_seen,
        "reading outside work tree inside compose must ask (approve={approve})"
    );
    let finished = all_views
        .iter()
        .find_map(|v| match v {
            View::CallFinished { status, .. } => Some(*status),
            _ => None,
        })
        .ok_or("missing CallFinished")?;
    let expected = if approve {
        writfold_harness::tool::Status::Ok
    } else {
        writfold_harness::tool::Status::Error
    };
    assert_eq!(finished, expected);
    Ok(())
}

/// `compose_adds_no_authority`: a look inside `compose` that would ask as a
/// direct call raises `View::Asked` inside `compose`, honoring refusal and approval.
#[test]
fn look_outside_tree_asks_operator_inside_compose() -> TestResult {
    run_outside_ask_case(false)?;
    run_outside_ask_case(true)
}
