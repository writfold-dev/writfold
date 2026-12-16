//! Exercise both independent detectors against this build of Core (#451).
#[test]
fn source_and_wire_controls() -> std::io::Result<()> {
    let kit = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/harness/witness/check.py");
    let output = std::process::Command::new("python3")
        .arg("-I")
        .arg(kit)
        .arg(env!("CARGO_BIN_EXE_writfold"))
        .output()?;
    assert!(
        output.status.success(),
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}
