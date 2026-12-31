//! PTY integration tests for `writfold-agent choose` (#1155).
use std::path::PathBuf;

#[test]
fn choose_pty_covers_prepaint_keys_selection_esc_ctrl_c_erasure_and_refusals() {
    let bin = PathBuf::from(env!("CARGO_BIN_EXE_writfold-agent"));
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/choose_pty.py");
    let ran = writfold_runtime::testdir::command("python3")
        .arg(&script)
        .arg(&bin)
        .output();
    let Ok(out) = ran else {
        eprintln!("choose_pty: python3 is not available; skipped");
        return;
    };
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(said.contains("choose pty: ok"), "{said}");
}
