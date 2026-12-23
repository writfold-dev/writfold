//! #1155: `writfold-agent choose` on a pseudo-terminal; the checks are
//! `choose_pty.py`.
use std::path::PathBuf;

#[test]
fn the_list_answers_on_a_terminal_and_gives_it_back() {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/choose_pty.py");
    let ran = writfold_runtime::testdir::command("python3")
        .arg(&script)
        .arg(env!("CARGO_BIN_EXE_writfold-agent"))
        .output();
    let Ok(out) = ran else {
        eprintln!("choose: python3 is not available; skipped");
        return;
    };
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(said.contains("choose: ok"), "{said}");
}
