//! Read the same tracked execution trail in two independent clones (#421).
#[test]
fn execution_replay() -> std::io::Result<()> {
    let output = std::process::Command::new("python3")
        .args([
            "-I",
            "-c",
            include_str!("kb_execution_replay.py"),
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
