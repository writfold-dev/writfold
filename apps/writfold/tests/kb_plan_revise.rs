//! Reorder pending work without changing what the run owes (#110).
#[test]
fn kb_plan_revise() -> std::io::Result<()> {
    let output = std::process::Command::new("python3")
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
