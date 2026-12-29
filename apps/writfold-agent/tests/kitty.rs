//! The kitty keyboard protocol probe and `shift+enter` newline (#1803),
//! driven in a pseudo-terminal by `kitty_pty.py`.
use std::path::PathBuf;

#[test]
fn shift_enter_uses_kitty_protocol_when_supported() -> Result<(), Box<dyn std::error::Error>> {
    let bin = env!("CARGO_BIN_EXE_writfold-agent");
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/kitty_pty.py");
    let status = writfold_runtime::testdir::command("python3")
        .arg(&script)
        .arg(bin)
        .status()?;
    assert!(status.success(), "kitty_pty.py failed");
    Ok(())
}
