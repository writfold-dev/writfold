//! A run's records are never a gate's subject (#1773): in a repository that
//! holds its KB, paths under the KB's `runs/` folder are outside every gate's
//! scope universe, so a wide scope (`**`) is not made stale by its own receipt
//! or later checkpoints; `gate run` and `policy --paths` say `left out: the
//! run's records (runs/**)`; editing a KB record outside `runs/` still makes
//! the gate stale; a scope naming `runs/` by itself is a `kb lint` error; and
//! a separate code repository's own `runs/` folder remains in scope.
mod support;

use support::{NOW, TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;
use writfold_kb::write::{Write, run::Checkpoint};

const RUN: &str = "run-20261101T090000Z-a1b2c3";

fn define_gate(dir: &std::path::Path, id: &str, scope: &str) -> TestResult {
    let gates = dir.join(".writfold/gates");
    std::fs::create_dir_all(&gates)?;
    let text = format!(
        "schema = \"writfold-gate/1\"\nid = \"{id}\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 60\nscope = [\"{scope}\"]\n"
    );
    std::fs::write(gates.join(format!("{id}.toml")), text)?;
    Ok(())
}

fn run_in(w: &World, cwd: &std::path::Path, verb: Verb, at: i64) -> TestResult<(String, u8)> {
    let mut req = w.request(verb);
    req.cwd = cwd.to_path_buf();
    req.now = Some(at);
    w.run(&req)
}

fn kb_status(w: &World, at: i64) -> TestResult<(String, u8)> {
    run_in(
        w,
        &w.kb,
        Verb::Gate(GateVerb::Status {
            run: Some(RUN.into()),
            repo: Some(w.kb.clone()),
        }),
        at,
    )
}

#[test]
fn wide_scope_in_kb_repo_stays_satisfied_after_receipt_and_checkpoint() -> TestResult {
    let w = world(&[])?;
    define_gate(&w.kb, "whole", "**")?;
    git(&w.kb, &["add", ".writfold/gates/whole.toml"])?;
    git(&w.kb, &["commit", "-m", "add whole gate"])?;

    let (ran, code) = run_in(
        &w,
        &w.kb,
        Verb::Gate(GateVerb::Run {
            id: "whole".into(),
            run: Some(RUN.into()),
            repo: Some(w.kb.clone()),
            record: None,
            base: None,
        }),
        NOW + 10,
    )?;
    assert_eq!(code, 0, "{ran}");
    assert!(
        ran.contains("left out: the run's records (runs/**)"),
        "{ran}"
    );

    // The gate's own receipt does not make it stale.
    let (st, code) = kb_status(&w, NOW + 20)?;
    assert_eq!(code, 0, "{st}");
    assert!(st.contains("gate whole [satisfied]"), "{st}");

    // Another checkpoint under `runs/` leaves it satisfied.
    let (_, code) = run_in(
        &w,
        &w.kb,
        Verb::Write(Write::Checkpoint(Checkpoint {
            run: Some(RUN.into()),
            new_run: None,
            note: "progress note".into(),
            artifacts: Vec::new(),
        })),
        NOW + 30,
    )?;
    assert_eq!(code, 0);
    let (st2, code) = kb_status(&w, NOW + 40)?;
    assert_eq!(code, 0, "{st2}");
    assert!(st2.contains("gate whole [satisfied]"), "{st2}");

    // `policy --paths whole` lists no `runs/` path and states what was left out.
    let (paths, code) = run_in(
        &w,
        &w.kb,
        Verb::Policy(writfold_kb::PolicyVerb::Paths {
            gate: "whole".into(),
        }),
        NOW + 50,
    )?;
    assert_eq!(code, 0, "{paths}");
    assert!(
        paths.contains("left out: the run's records (runs/**)"),
        "{paths}"
    );
    assert!(
        !paths.lines().any(|l| l.starts_with("path runs/")),
        "{paths}"
    );

    // Editing a KB file outside `runs/` makes the gate stale.
    std::fs::write(w.kb.join("note.txt"), "changed\n")?;
    let (st3, code) = kb_status(&w, NOW + 60)?;
    assert_eq!(code, 2, "{st3}");
    assert!(st3.contains("gate whole [stale]"), "{st3}");
    assert!(st3.contains("why: changed in scope: note.txt"), "{st3}");
    Ok(())
}

#[test]
fn lint_refuses_scope_naming_runs_only_and_allows_wide_scope() -> TestResult {
    let w = world(&[])?;
    define_gate(&w.kb, "whole", "**")?;
    let (ok_text, ok_code) = run_in(
        &w,
        &w.kb,
        Verb::Lint {
            paths: Vec::new(),
            repo: None,
            deny_warnings: false,
            records: false,
            rename: None,
        },
        NOW + 10,
    )?;
    assert_eq!(ok_code, 0, "{ok_text}");

    define_gate(&w.kb, "bad", "runs/**")?;
    let mut req = w.request(Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: false,
        rename: None,
    });
    req.cwd = w.kb.clone();
    req.now = Some(NOW + 20);
    req.json = true;
    let (bad_text, bad_code) = w.run(&req)?;
    assert_ne!(bad_code, 0, "{bad_text}");
    assert!(bad_text.contains("policy.scope-runs"), "{bad_text}");
    Ok(())
}

#[test]
fn separate_code_repo_keeps_its_own_runs_folder_in_scope() -> TestResult {
    let w = world(&[])?;
    std::fs::create_dir_all(w.code.join("runs"))?;
    std::fs::write(w.code.join("runs/bench.txt"), "v1\n")?;
    git(&w.code, &["add", "runs/bench.txt"])?;
    git(&w.code, &["commit", "-m", "add code runs file"])?;
    define_gate(&w.code, "code-all", "**")?;

    let (paths, code) = run_in(
        &w,
        &w.code,
        Verb::Policy(writfold_kb::PolicyVerb::Paths {
            gate: "code-all".into(),
        }),
        NOW + 10,
    )?;
    assert_eq!(code, 0, "{paths}");
    assert!(paths.contains("runs/bench.txt"), "{paths}");
    assert!(!paths.contains("left out: the run's records"), "{paths}");
    Ok(())
}
