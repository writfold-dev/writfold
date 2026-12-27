//! What a gate's output holds and what may be an output (#1518, #1637): a
//! submodule of the tree, and a file.
use super::{TestResult, define, run_as, world};
use std::path::Path;
use writfold_kb::gate::contain::Contain;

/// An output that holds a submodule of the tree leaves the submodule's
/// `.git` read-only; a repository a build made there for itself is its own
/// to write (#1518).
#[test]
fn a_submodule_inside_an_output_keeps_its_git_directory() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let w = world(&[])?;
    let git = |at: &Path, args: &[&str]| -> TestResult {
        let who = ["-c", "user.name=t", "-c", "user.email=t@example.invalid"];
        let done = std::process::Command::new("git")
            .arg("-C")
            .arg(at)
            .args(who)
            .args(args)
            .output()?;
        let said = String::from_utf8_lossy(&done.stderr);
        assert!(done.status.success(), "{args:?}: {said}");
        Ok(())
    };
    for name in ["out/sub", "out/clone"] {
        let at = w.code.join(name);
        std::fs::create_dir_all(&at)?;
        git(&at, &["init", "-q"])?;
        git(&at, &["commit", "-q", "--allow-empty", "-m", "one"])?;
    }
    git(&w.code, &["add", "out/sub"])?;
    git(&w.code, &["commit", "-q", "-m", "a submodule"])?;
    let script = "echo a > out/sub/built && echo b > out/clone/.git/made && \
        ! (echo c > out/sub/.git/made) 2>/dev/null && ! mv out/sub out/moved 2>/dev/null";
    define(&w.kb, "held", script, "outputs = [\"out\"]\n")?;
    let (text, exit) = run_as(&w, "held", Contain::default())?;
    assert_eq!(exit, 0, "{text}");
    assert!(!w.code.join("out/sub/.git/made").exists());
    assert!(w.code.join("out/clone/.git/made").is_file());
    Ok(())
}

/// A file that is there can be an output, as a lock file is.
#[test]
fn an_existing_file_can_be_an_output() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let w = world(&[])?;
    std::fs::write(w.code.join("made.lock"), "old\n")?;
    let script = "echo new > made.lock && ! (echo x > nowrite) 2>/dev/null";
    define(&w.kb, "locked", script, "outputs = [\"made.lock\"]\n")?;
    let (text, exit) = run_as(&w, "locked", Contain::default())?;
    assert_eq!(exit, 0, "{text}");
    assert_eq!(std::fs::read_to_string(w.code.join("made.lock"))?, "new\n");
    Ok(())
}

/// A submodule that is not checked out keeps its folder: nothing is made in
/// it, and the rest of the output is written. Without its folder the gate
/// does not run.
#[test]
fn a_submodule_that_is_not_checked_out_keeps_its_folder() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let w = world(&[])?;
    let commit = "160000,1111111111111111111111111111111111111111,out/sub";
    for args in [
        &["update-index", "--add", "--cacheinfo", commit][..],
        &["commit", "-q", "-m", "a submodule"],
    ] {
        let done = std::process::Command::new("git")
            .arg("-C")
            .arg(&w.code)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .output()?;
        assert!(done.status.success(), "{args:?}");
    }
    std::fs::create_dir_all(w.code.join("out/sub"))?;
    let script =
        "echo a > out/x && ! mkdir out/sub/.git 2>/dev/null && ! mv out/sub out/moved 2>/dev/null";
    define(&w.kb, "empty", script, "outputs = [\"out\"]\n")?;
    let (text, exit) = run_as(&w, "empty", Contain::default())?;
    assert_eq!(exit, 0, "{text}");
    assert_eq!(std::fs::read_dir(w.code.join("out/sub"))?.count(), 0);
    std::fs::remove_dir(w.code.join("out/sub"))?;
    let (text, exit) = run_as(&w, "empty", Contain::default())?;
    assert_ne!(exit, 0, "{text}");
    assert!(!w.code.join("out/sub").exists());
    Ok(())
}

/// A submodule's place inside an output that is a link refuses the run.
#[test]
fn a_submodule_whose_place_is_a_link_refuses_the_run() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let w = world(&[])?;
    let commit = "160000,1111111111111111111111111111111111111111,out/sub";
    let done = std::process::Command::new("git")
        .arg("-C")
        .arg(&w.code)
        .args(["update-index", "--add", "--cacheinfo", commit])
        .output()?;
    assert!(done.status.success());
    std::fs::create_dir_all(w.code.join("out"))?;
    std::fs::create_dir_all(w.code.join("elsewhere"))?;
    std::os::unix::fs::symlink("../elsewhere", w.code.join("out/sub"))?;
    define(&w.kb, "linked", "echo a > out/x", "outputs = [\"out\"]\n")?;
    let (text, exit) = run_as(&w, "linked", Contain::default())?;
    assert_ne!(exit, 0, "{text}");
    assert!(!w.code.join("out/x").exists());
    Ok(())
}

/// A file output that has another name is not written: the other name would
/// change with it.
#[test]
fn a_file_output_with_two_names_refuses_the_run() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let w = world(&[])?;
    std::fs::write(w.code.join("made.lock"), "old\n")?;
    std::fs::hard_link(w.code.join("made.lock"), w.code.join("other"))?;
    let script = "echo new > made.lock";
    define(&w.kb, "twice", script, "outputs = [\"made.lock\"]\n")?;
    let (text, exit) = run_as(&w, "twice", Contain::default())?;
    assert_ne!(exit, 0, "{text}");
    assert_eq!(std::fs::read_to_string(w.code.join("other"))?, "old\n");
    Ok(())
}
