//! Reorder pending work without changing what the run owes (#110).
mod own_home;
#[test]
fn kb_plan_revise() -> std::io::Result<()> {
    let output = crate::own_home::command("python3")
        .args([
            "-I",
            "-B",
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/kb_plan_revise/cases.py"),
            env!("CARGO_BIN_EXE_writfold"),
        ])
        .output()?;
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}
