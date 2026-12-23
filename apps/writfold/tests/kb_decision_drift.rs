//! Read accepted material and cached evidence independently (#422).
mod own_home;
#[test]
fn decision_drift() -> std::io::Result<()> {
    let output = crate::own_home::command("python3")
        .args([
            "-I",
            "-B",
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/decision_drift/cases.py"),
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
