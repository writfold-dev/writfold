//! Step 2 (#1865) acceptance tests for `compose` proposing `change:N`:
//! marker guard enforcement and 14-file whole-change staleness refusal.
use super::compose_lean::{TestResult, compose_step, where_for};
use crate::compose::bounds::Bounds;
use crate::compose::guest::{EvalOutcome, LookRequest, LookResponse, eval_script};
use crate::core_policy::CorePolicy;
use crate::session::tool_set;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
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

const MARKER_GUARD_CASES: &[(&str, &str)] = &[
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
    let want_next = "next: end the script, and decide on its result in your next response";
    for &(label, script) in MARKER_GUARD_CASES {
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

pub(super) fn make_fourteen_repo(name: &str) -> TestResult<(Dir, PathBuf)> {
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

pub(super) fn snapshot_fourteen(kb: &Path) -> BTreeMap<String, Vec<u8>> {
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

pub(super) fn rename_script() -> &'static str {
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

pub(super) fn settle_calls(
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

pub(super) fn merge_step(from: &str) -> ModelStep {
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
        assert_eq!(
            after_move,
            snapshot_fourteen(&kb),
            "{case}: merge must not write any file when one moved"
        );
    }
    Ok(())
}
