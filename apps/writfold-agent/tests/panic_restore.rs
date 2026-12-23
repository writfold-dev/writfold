//! #453: the terminal is given back after a panic on a worker thread. The
//! probe is the real `terminal.rs` (see `examples/panic_restore.rs`); the
//! pseudo-terminal check is `panic_restore.py`. Nothing in the shipped
//! binary can panic on purpose.
use std::path::PathBuf;

fn probe() -> Option<PathBuf> {
    // target/debug/deps/<this test> -> target/debug/examples/panic_restore
    let exe = std::env::current_exe().ok()?;
    let found = exe
        .parent()?
        .parent()?
        .join("examples")
        .join("panic_restore");
    found.is_file().then_some(found)
}

#[test]
fn the_terminal_is_restored_after_a_worker_thread_panics() {
    let Some(probe) = probe() else {
        eprintln!("panic_restore: the example is not built (cargo test builds it); skipped");
        return;
    };
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/panic_restore.py");
    let ran = writfold_runtime::testdir::command("python3")
        .arg(&script)
        .arg(&probe)
        .output();
    let Ok(out) = ran else {
        eprintln!("panic_restore: python3 is not available; skipped");
        return;
    };
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(said.contains("panic restore: ok"), "{said}");
}
