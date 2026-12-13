//! A gate whose command asks a model (#266) runs as published in
//! `docs/guide/recipes/model-gate.sh`, against the stand-in evaluator in
//! `fixtures/model-gate/` (it asks no model). A missing evaluator and an
//! abstention read `unknown` and stay owed; a judged violation fails; only
//! a judgment that the rubric is met satisfies the gate; an edited rubric
//! makes it stale; a clone without the kept result never reads it as met.
use std::path::Path;
use std::process::Command;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

#[test]
fn only_a_judgment_that_the_rubric_is_met_satisfies_the_gate() -> Result {
    let dir = std::env::temp_dir().join(format!("writfold-model-gate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let bin = dir.with_extension("bin");
    let _ = std::fs::remove_dir_all(&bin);
    std::fs::create_dir_all(&bin)?;
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_writfold"), bin.join("writfold"))?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = Command::new("sh")
        .arg(root.join("docs/guide/recipes/model-gate.sh"))
        .arg(&dir)
        .arg(root.join("fixtures/model-gate/bin"))
        .env(
            "PATH",
            format!(
                "{}:{}",
                bin.display(),
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env_remove("WRITFOLD_KB")
        .env_remove("WRITFOLD_SESSION")
        .env_remove("MODEL_STANDIN_MODE")
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&bin);
    assert!(out.status.success(), "{text}");
    let section = |title: &str| -> String {
        text.split("\n## ")
            .find(|s| s.starts_with(title))
            .unwrap_or_default()
            .to_owned()
    };
    let cases = [
        (
            "evaluator not installed",
            "[unknown] observed unknown exit=127",
        ),
        ("evaluator abstains", "[unknown] observed unknown exit=2"),
        (
            "evaluator judges a violation",
            "[failed] observed fail exit=1",
        ),
        (
            "evaluator judges the rubric met",
            "[satisfied] observed pass exit=0",
        ),
        (
            "rubric edited",
            "why: changed in scope: policies/release-claims/rubric.md",
        ),
        (
            "fresh clone without the evidence",
            "retained evidence result.json is not here",
        ),
    ];
    for (title, want) in cases {
        let s = section(title);
        assert!(s.contains(want), "{title}: want {want:?}\n{s}");
    }
    assert!(!section("fresh clone without the evidence").contains("[satisfied]"));
    Ok(())
}
