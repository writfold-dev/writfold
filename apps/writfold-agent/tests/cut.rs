//! #1542: a gate call that a kill cut is answered at a terminal, and in
//! `open` it is said and let through; the checks are `cut_pty.py`.
use std::path::PathBuf;

#[test]
fn a_cut_gate_call_is_answered_at_a_terminal_and_said_in_open() {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/cut_pty.py");
    let mut command = writfold_runtime::testdir::command("python3");
    command
        .arg(&script)
        .arg(env!("CARGO_BIN_EXE_writfold-agent"));
    if !writfold_runtime::contain::available() {
        eprintln!("containment is unavailable here; no gate runs, so the scenes are skipped");
        command.arg("--no-commands");
    }
    let ran = command.output();
    let Ok(out) = ran else {
        eprintln!("cut: python3 is not available; skipped");
        return;
    };
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(said.contains("cut: ok"), "{said}");
}
