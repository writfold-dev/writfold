//! One row of the measurement of what a build needs inside the sandbox
//! (#1061): `docs/rfcs/2026-12-23-first-start-in-a-project/measure.sh` makes
//! the folders and runs this once a row, through the `run` tool itself.
//! Built only with the `measure` feature: these are no tests of the tree.
use super::*;
use crate::roots::{Machine, Roots, Shared};

fn var(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

fn list(name: &str) -> Vec<PathBuf> {
    let all = var(name);
    let parts = all.split(':').filter(|part| !part.is_empty());
    parts.map(PathBuf::from).collect()
}

/// What a box would name for each program of `MEASURE_PROGRAMS`.
fn offered(home: &std::path::Path, tree: &std::path::Path) {
    for program in list("MEASURE_PROGRAMS") {
        let shared = Shared::default();
        shared.open(Roots::default(), Some(home.to_owned()), tree);
        shared.present(true);
        let name = program
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        let met = shared.met(CallId(9), &name.unwrap_or_default(), &program);
        println!("offered {}: {met:?}", program.display());
    }
}

/// The `run` tool over `tree`, as a session has it.
fn runner(tree: &std::path::Path) -> Result<(Dir, Run), String> {
    let (dir, _) = super::tree("measure")?;
    let run = Run {
        trees: Default::default(),
        kb: tree.to_owned(),
        work: Default::default(),
        tree: tree.to_owned(),
        given: Default::default(),
        seen: Seen::default(),
        retained: crate::tools::Retained::default(),
        stops: Arc::default(),
        known: Default::default(),
        roots: Default::default(),
        approvals: Default::default(),
        session: "measure".into(),
        work: Default::default(),
    };
    Ok((dir, run))
}

/// One layout of the acceptance of #1062: a first start, one yes at the
/// box, the next start, and there the measured commands, with nothing else
/// told and no file written by hand. `measure.sh accept` runs it.
#[test]
fn an_acceptance_row() -> TestResult {
    let tree = PathBuf::from(var("MEASURE_TREE"));
    let home = PathBuf::from(var("MEASURE_HOME"));
    let machine = Machine {
        path: list("MEASURE_PATH"),
        ..Machine::default()
    };
    let start = || {
        let shared = Shared::default();
        shared.open(Roots::default(), Some(home.clone()), &tree);
        shared.present(true);
        shared
    };
    println!("<<<");
    let first = start();
    let mut answers = 0;
    if let Some(asked) = first.first(&machine) {
        answers += 1;
        for folder in &asked.folders {
            println!("box shows {}", folder.display());
        }
        for folder in &asked.left_out {
            println!("box leaves out {}", folder.display());
        }
        println!("yes: {}", first.answer_first(&asked, true));
    }
    let next = start();
    println!("answers: {answers}");
    println!("second start asks: {}", next.first(&machine).is_some());
    let (_guard, mut run) = runner(&tree)?;
    run.roots = next;
    for (id, line) in (10..).zip(var("MEASURE_LINES").lines()) {
        let args = serde_json::json!({"write": true, "timeout_s": 600, "why": "measuring"});
        let mut asked = call(line, args);
        asked.id = CallId(id);
        run.approve(&asked);
        let said = run.run_given(&asked, &mut |_| {});
        let passed = said.text.lines().any(|row| row == "exit 0");
        println!("{} `{line}`", if passed { "PASS" } else { "FAIL" });
        if !passed {
            println!("{}", said.text);
        }
    }
    println!(">>>");
    Ok(())
}

#[test]
fn a_row() -> TestResult {
    let tree = PathBuf::from(var("MEASURE_TREE"));
    let env = var("MEASURE_ENV");
    let roots = Roots {
        bind: list("MEASURE_BIND"),
        path: list("MEASURE_PATH"),
        env: (env.split(';').filter_map(|pair| pair.split_once('=')))
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect(),
        ..Roots::default()
    };
    let home = PathBuf::from(var("MEASURE_HOME"));
    offered(&home, &tree);
    let (_guard, run) = runner(&tree)?;
    // As a session opens them, so a failure says what it would say there.
    // With `MEASURE_KEPT`, the folders are those kept as said yes to.
    let roots = if var("MEASURE_KEPT") == "yes" {
        Roots::default()
    } else {
        roots
    };
    run.roots.open(roots, Some(home), &tree);
    run.roots.present(true);
    let network = var("MEASURE_NETWORK") == "yes";
    let args = serde_json::json!({"write": true, "network": network, "timeout_s": 600, "why": "measuring"});
    let asked = call(&var("MEASURE_LINE"), args);
    run.approve(&asked);
    let said = run.run_given(&asked, &mut |_| {});
    println!("<<<\n{}\n>>>", said.text);
    Ok(())
}
