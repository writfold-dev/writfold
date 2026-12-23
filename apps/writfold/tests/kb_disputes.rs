//! Declared disputes travel with the live decision, not its graph neighbours (#139).
mod own_home;
#[test]
fn kb_disputes() -> std::io::Result<()> {
    let output = crate::own_home::command("python3")
        .args([
            "-I",
            "-c",
            include_str!("kb_disputes.py"),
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
