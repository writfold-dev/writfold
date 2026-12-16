//! Inspect only a synthetic project, including through an actual PTY.
#[test]
fn inspect_core() -> std::io::Result<()> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let output = std::process::Command::new("python3")
        .arg("-I")
        .arg(root.join("tests/console.py"))
        .arg(env!("CARGO_BIN_EXE_writfold-agent"))
        .output()?;
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}
