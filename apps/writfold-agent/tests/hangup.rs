//! #1178: a session whose terminal goes away leaves; the checks are
//! `hangup_pty.py`.
use std::path::PathBuf;

#[test]
fn a_session_whose_terminal_goes_away_leaves() {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/hangup_pty.py");
    let mut command = writfold_runtime::testdir::command("python3");
    command
        .arg(&script)
        .arg(env!("CARGO_BIN_EXE_writfold-agent"));
    if !writfold_runtime::contain::available() {
        eprintln!(
            "containment is unavailable here; run refuses, so the closes while a command runs are skipped"
        );
        command.arg("--no-commands");
    }
    let ran = command.output();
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
