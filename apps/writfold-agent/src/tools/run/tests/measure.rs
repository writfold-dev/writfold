//! One row of the measurement of what a build needs inside the sandbox
//! (#1061): `docs/rfcs/2026-12-23-first-start-in-a-project/measure.sh` makes
//! the folders and runs this once a row, through the `run` tool itself.
use super::*;
use crate::roots::{Roots, Shared};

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

#[test]
#[ignore = "run by measure.sh, which makes its folders"]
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
    let (_guard, run) = {
        let (dir, _) = super::tree("measure")?;
        let run = Run {
            trees: Default::default(),
            kb: tree.clone(),
            tree: tree.clone(),
            held: crate::tools::SESSION_GRANTS,
            seen: Seen::default(),
            retained: crate::tools::Retained::default(),
            stops: Arc::default(),
            known: Default::default(),
            roots: Default::default(),
            approvals: Default::default(),
            session: "measure".into(),
        };
        (dir, run)
    };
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
    let said = run.run(&asked, &mut |_| {});
    println!("<<<\n{}\n>>>", said.text);
    Ok(())
}
