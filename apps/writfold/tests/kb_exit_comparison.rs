//! Recorded loop exits survive a cold read of one KB commit (#429, #111).
mod own_home;
#[test]
fn kb_exit_comparison() -> std::io::Result<()> {
    let output = crate::own_home::command("python3")
        .args([
            "-I",
            "-B",
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/kb_exit_comparison/cases.py"
            ),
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
