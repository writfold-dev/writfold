//! #1720: a write that was made is exit 0 while another process holds the
//! index, and ten writers at once count no exit 2; the checks are
//! `kb_made_write.py`.
mod own_home;
use std::path::PathBuf;

#[test]
fn a_write_that_was_made_is_exit_0_while_the_index_is_busy() {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/kb_made_write.py");
    let ran = crate::own_home::command("python3")
        .arg(&script)
        .arg(env!("CARGO_BIN_EXE_writfold"))
        .output();
    let Ok(out) = ran else {
        eprintln!("made: python3 is not available; skipped");
        return;
    };
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && said.contains("made: ok"),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
