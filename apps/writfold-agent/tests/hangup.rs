//! #1178: a session whose terminal goes away leaves; the checks are
//! `hangup_pty.py`.
use std::path::PathBuf;

#[test]
fn a_session_whose_terminal_goes_away_leaves() {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/hangup_pty.py");
    let ran = writfold_runtime::testdir::command("python3")
        .arg(&script)
        .arg(env!("CARGO_BIN_EXE_writfold-agent"))
        .output();
    let Ok(out) = ran else {
        eprintln!("hangup: python3 is not available; skipped");
        return;
    };
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(said.contains("hangup: ok"), "{said}");
}
