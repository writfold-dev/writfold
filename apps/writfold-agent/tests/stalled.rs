//! Stalled-PTY tests for the dedicated frame writer thread (#1794), driven by
//! `stalled_pty.py`.
use std::path::PathBuf;

#[test]
fn stalled_pty_esc_interrupts_within_budget_and_scrollback_survives()
-> Result<(), Box<dyn std::error::Error>> {
    let agent = env!("CARGO_BIN_EXE_writfold-agent");
    let writfold = PathBuf::from(agent)
        .parent()
        .ok_or("no target dir")?
        .join("writfold");
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/stalled_pty.py");
    let status = writfold_runtime::testdir::command("python3")
        .arg(&script)
        .arg(agent)
        .arg(writfold)
        .status()?;
    assert!(status.success(), "stalled_pty.py failed");
    Ok(())
}
