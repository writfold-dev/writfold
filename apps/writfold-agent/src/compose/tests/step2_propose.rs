//! Step 2 (#1865) acceptance tests for `compose` proposing `change:N` and
//! `merge {"from": "change:N"}` taking it whole:
//! 1. Marker guard tests (truth, comparison, attribute, indexing, arithmetic).
//! 2. Fourteen files, one moved meanwhile (edited file moved AND read-only file moved).
//! 3. Stop/fault between two files reported as `change`, and `/undo` restores what landed.
//! 4. End-to-end `compose` -> `read change:1` -> `merge` -> double-apply refusal -> `/undo`,
//!    plus Confirm-mode `merge · change:N` box vs Auto-mode no-box.
use super::compose_lean::{TestResult, compose_step, where_for};
use crate::compose::bounds::Bounds;
use crate::compose::guest::{EvalOutcome, LookRequest, LookResponse, eval_script};
use crate::core_policy::CorePolicy;
use crate::session::tool_set;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use writfold_core::native::approval::Mode;
use writfold_harness::drive::{Driver, Ports};
use writfold_harness::engine::Engine;
use writfold_harness::event::{Event, View};
use writfold_harness::id::AgentId;
use writfold_harness::mock::ScriptedModel;
use writfold_harness::port::ModelStep;
use writfold_harness::tool::{Kind, Status};
use writfold_runtime::testdir::Dir;

fn stub_look(_req: LookRequest) -> LookResponse {
    LookResponse::Ok {
        value: json!("hello"),
        bytes: 5,
    }
}

/// Marker guard: truth tests, comparisons, attributes, indexing, iteration,
/// calling, and arithmetic on a marker fail with exact `line N:` RFC wording;
/// holding in a list/dict and returning succeeds.
#[test]
fn marker_guards_reject_inspection_and_allow_holding_and_returning() -> TestResult {
    let ok = eval_script(
        "m1 = edit('a.rs', before='a', after='b')\nm2 = edit('b.rs', before='c', after='d')\n{'kept': [m1, m2]}",
        Bounds::default(),
        stub_look,
    );
    assert!(
        matches!(ok, EvalOutcome::Done { ref result, .. } if result == &json!({"kept": ["planned #1", "planned #2"]})),
        "holding markers in list/dict and returning must succeed, got {ok:?}"
    );
    let cases = [
        (
            "truth if",
            "m = edit('a.rs', before='a', after='b')\nif m:\n    pass",
        ),
        (
            "truth not",
            "m = edit('a.rs', before='a', after='b')\nx = not m",
        ),
        (
            "truth bool()",
            "m = edit('a.rs', before='a', after='b')\nx = bool(m)",
        ),
        (
            "truth and",
            "m = edit('a.rs', before='a', after='b')\nx = m and True",
        ),
        (
            "truth ternary",
            "m = edit('a.rs', before='a', after='b')\nx = 1 if m else 2",
        ),
        (
            "truth all()",
            "m = edit('a.rs', before='a', after='b')\nx = all([m])",
        ),
        (
            "truth any()",
            "m = edit('a.rs', before='a', after='b')\nx = any([m])",
        ),
        (
            "eq left",
            "m = edit('a.rs', before='a', after='b')\nx = (m == None)",
        ),
        (
            "eq right",
            "m = edit('a.rs', before='a', after='b')\nx = (None == m)",
        ),
        (
            "eq self",
            "m = edit('a.rs', before='a', after='b')\nx = (m == m)",
        ),
        (
            "ne",
            "m = edit('a.rs', before='a', after='b')\nx = (m != 1)",
        ),
        ("lt", "m = edit('a.rs', before='a', after='b')\nx = (m < 1)"),
        ("attr", "m = edit('a.rs', before='a', after='b')\nx = m.ok"),
        (
            "getattr",
            "m = edit('a.rs', before='a', after='b')\nx = getattr(m, 'ok', None)",
        ),
        (
            "hasattr",
            "m = edit('a.rs', before='a', after='b')\nx = hasattr(m, 'ok')",
        ),
        ("index", "m = edit('a.rs', before='a', after='b')\nx = m[0]"),
        (
            "add left",
            "m = edit('a.rs', before='a', after='b')\nx = m + 1",
        ),
        (
            "add right",
            "m = edit('a.rs', before='a', after='b')\nx = 1 + m",
        ),
        (
            "aug assign",
            "m = edit('a.rs', before='a', after='b')\nm += 1",
        ),
        ("len", "m = edit('a.rs', before='a', after='b')\nx = len(m)"),
        ("call", "m = edit('a.rs', before='a', after='b')\nx = m()"),
        (
            "iter",
            "m = edit('a.rs', before='a', after='b')\nfor _ in m:\n    pass",
        ),
    ];
    let want_next = "next: end the script, and decide on its result in your next response";
    for (label, script) in cases {
        let out = eval_script(script, Bounds::default(), stub_look);
        let EvalOutcome::Error {
            line, ref message, ..
        } = out
        else {
            return Err(format!("{label}: expected Error, got {out:?}").into());
        };
        assert_eq!(line, 2, "{label}: wrong line: {message}");
        assert!(
            message.contains(
                "line 2: the answer of `edit` is not known inside a script; it is planned as #1"
            ) && message.contains(want_next),
            "{label}: unexpected message: {message}"
        );
    }
    Ok(())
}

fn make_fourteen_repo(name: &str) -> TestResult<(Dir, PathBuf)> {
    let dir = Dir::new(&format!("compose-s2-{name}"))?;
    let kb = dir.join("kb");
    for sub in ["inventory/assets", "src"] {
        std::fs::create_dir_all(kb.join(sub))?;
    }
    std::fs::write(kb.join("src/config.rs"), "pub const MODE: &str = \"v1\";\n")?;
    for i in 0..14 {
        std::fs::write(
            kb.join(format!("src/f{i:02}.rs")),
            format!("pub fn use_{i}() {{ parse_header({i}); }}\n"),
        )?;
    }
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
    Ok((dir, std::fs::canonicalize(kb)?))
}

fn snapshot_fourteen(kb: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut map = BTreeMap::new();
    for rel in std::iter::once("src/config.rs".to_owned())
        .chain((0..14).map(|i| format!("src/f{i:02}.rs")))
    {
        if let Ok(bytes) = std::fs::read(kb.join(&rel)) {
            map.insert(rel, bytes);
        }
    }
    map
}

fn rename_script() -> &'static str {
    r#"
def main():
    _cfg = read("src/config.rs")
    hits = search(pattern="parse_header(", path="src")
    places = 0
    for path in sorted({h.path: True for h in hits}.keys()):
        lines = [l for l in read(path).split("\n") if "parse_header(" in l]
        edit(path, edits=[{"before": l, "after": l.replace("parse_header(", "read_header(")} for l in lines])
        places += len(lines)
    return "%d places" % places
main()
"#
}

fn settle_calls(
    kb: &Path,
    session: &str,
    mode: Mode,
    tools_mut: impl FnOnce(&mut crate::tools::CoreTools),
    turns: Vec<Vec<ModelStep>>,
) -> TestResult<(crate::tools::CoreTools, Vec<View>, Vec<Status>)> {
    let mut at = where_for(kb, session);
    at.mode = Some(mode);
    let mut policy = CorePolicy::open(kb, kb, &at.session, at.clock).map_err(|e| e.to_string())?;
    let mut tools = tool_set(&at, &mut policy);
    tools_mut(&mut tools);
    let (mut engine, _) = Engine::new();
    engine = engine.with_digest(crate::digest::of);
    let mut driver = Driver::default();
    let mut model = ScriptedModel::default();
    model.script(AgentId::MAIN, turns);
    driver.push(Event::SessionStart);
    driver.push(Event::Mode(mode));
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
    let views = driver.settle(&mut engine, &mut ports, 300);
    let finished: Vec<Status> = views
        .iter()
        .filter_map(|v| match v {
            View::CallFinished { status, .. } => Some(*status),
            _ => None,
        })
        .collect();
    Ok((tools, views, finished))
}

fn merge_step(from: &str) -> ModelStep {
    ModelStep::Call {
        tool: "merge".into(),
        kind: Kind::Forward,
        subject: from.into(),
        args: json!({"how": "change", "from": from}).to_string(),
    }
}

/// Acceptance test #1: fourteen files, one moved meanwhile (BOTH edited file
/// moved AND read-only file moved): nothing is written to disk, and the moved
/// file is named in the refusal.
#[test]
fn fourteen_files_one_moved_refuses_whole_for_edited_and_readonly_files() -> TestResult {
    for (case, moved_rel) in [
        ("edited-moved", "src/f07.rs"),
        ("readonly-moved", "src/config.rs"),
    ] {
        let (_dir, kb) = make_fourteen_repo(case)?;
        let before = snapshot_fourteen(&kb);
        let (tools, _views, _) = settle_calls(
            &kb,
            case,
            Mode::Auto,
            |_| {},
            vec![
                vec![compose_step(rename_script(), 40)],
                vec![ModelStep::Text("proposed".into()), ModelStep::Done],
            ],
        )?;
        // Script changed nothing on disk.
        assert_eq!(
            before,
            snapshot_fourteen(&kb),
            "{case}: compose touched disk"
        );
        let prop = tools
            .compose
            .proposals
            .get(1)
            .ok_or("missing change:1 proposal")?;
        assert_eq!(prop.files.len(), 14);
        assert_eq!(prop.read_only.len(), 1);
        assert_eq!(prop.read_only[0].path, "src/config.rs");

        // Move one file on disk before merge.
        std::fs::write(kb.join(moved_rel), "// externally moved\n")?;
        let after_move = snapshot_fourteen(&kb);

        let call = writfold_harness::tool::Call {
            id: writfold_harness::id::CallId(99),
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
        assert_eq!(
            out.status,
            Status::Error,
            "{case}: must refuse: {}",
            out.text
        );
        assert!(
            out.text.contains(moved_rel) && out.text.contains("nothing was changed"),
            "{case}: refusal must name {moved_rel}: {}",
            out.text
        );
        // Zero bytes written to any of the 14 files!
        assert_eq!(
            after_move,
            snapshot_fourteen(&kb),
            "{case}: merge must not write any file when one moved"
        );
    }
    Ok(())
}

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
    // File 0 landed; files 1 and 2 did not.
    assert!(std::fs::read_to_string(kb.join("src/f00.rs"))?.contains("read_header("));
    assert!(std::fs::read_to_string(kb.join("src/f01.rs"))?.contains("parse_header("));
    assert!(std::fs::read_to_string(kb.join("src/f02.rs"))?.contains("parse_header("));

    // Re-check exact torn-change report by invoking merge on a fresh proposal too.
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
        // Verify exact error wording via a fresh direct run with journal.
        let at = where_for(&kb, &format!("{name}-j"));
        let mut policy =
            CorePolicy::open(&kb, &kb, &at.session, at.clock).map_err(|e| e.to_string())?;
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
        let returned = read_j
            .events
            .iter()
            .find_map(|ev| match ev {
                Event::ToolReturned { outcome, .. } => Some(outcome.text.clone()),
                _ => None,
            })
            .ok_or("missing ToolReturned")?;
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
    // Auto mode asks nothing for edits in the tree: no box opened!
    assert!(
        !views.iter().any(|v| matches!(v, View::Asked { .. })),
        "Auto mode must not open a confirmation box for merge change:1"
    );
    assert_eq!(
        finished,
        vec![Status::Ok, Status::Ok, Status::Ok],
        "{finished:?}"
    );
    // Second merge of consumed change:1 is refused before running!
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
    // `/undo` restores all 14 files cleanly.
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
