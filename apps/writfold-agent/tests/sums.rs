//! #1693: the session's sum, the record of use and the count of a journal
//! give the same requests and tokens; the checks are `sums_pty.py`.
use std::path::PathBuf;

#[test]
fn the_three_sums_of_a_session_with_a_cut_a_child_and_a_refusal_agree() {
    let tmux = writfold_runtime::testdir::command("tmux")
        .arg("-V")
        .output();
    if tmux.is_err() {
        eprintln!("sums: tmux is not available; skipped");
        return;
    }
    let tests = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    let ran = writfold_runtime::testdir::command("python3")
        .arg(tests.join("sums_pty.py"))
        .arg(env!("CARGO_BIN_EXE_writfold-agent"))
        .output();
    let Ok(out) = ran else {
        eprintln!("sums: python3 is not available; skipped");
        return;
    };
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && said.contains("sums: ok"),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
