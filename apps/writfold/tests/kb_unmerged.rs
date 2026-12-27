//! #1719: a record Git left unmerged is reported and none of its text is
//! shown; the checks are `kb_unmerged.py`.
use std::path::PathBuf;

#[test]
fn an_unmerged_record_is_reported_and_not_shown() {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/kb_unmerged.py");
    let ran = std::process::Command::new("python3")
        .arg(&script)
        .arg(env!("CARGO_BIN_EXE_writfold"))
        .output();
    let Ok(out) = ran else {
        eprintln!("unmerged: python3 is not available; skipped");
        return;
    };
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && said.contains("unmerged: ok"),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
