//! Repositories nested in the work tree, in a real sandbox (#1337): which
//! are kept, what still works in one, and what a command makes of its own.
use super::observed::{built, repository};
use super::*;
use std::path::Path;

/// A repository nested in the tree is read-only as the tree's own `.git` is,
/// and the folders above it stay in place (#1337).
#[test]
fn a_nested_repository_is_read_only_and_held_where_it_is() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = built("nested-git")?;
    repository(&run.tree.join("lib/vendor"), "out/\n", &run.tree)?;
    let ask =
        |line: &str| run.run_given(&call(line, serde_json::json!({"write": true})), &mut |_| {});
    for line in [
        "echo x > lib/vendor/.git/hooks/pre-commit",
        "echo x >> lib/vendor/.git/config",
        "echo ../x > lib/vendor/.git/commondir",
        "rm -rf lib/vendor/.git",
        "mv lib/vendor lib/other",
        "mv lib other",
    ] {
        let kept = ask(line);
        let refused = ["Read-only file system", "Device or resource busy"];
        assert!(
            refused.iter().any(|words| kept.text.contains(words)),
            "{line}: {}",
            kept.text
        );
        assert!(!kept.text.contains("violation"), "{line}: {}", kept.text);
    }
    let said = ask("echo x > lib/vendor/.git/hooks/pre-commit");
    assert!(
        said.text.contains("note: lib/vendor/.git is read-only"),
        "{}",
        said.text
    );
    let beside = ask("echo x > lib/vendor/source");
    assert_eq!(beside.status, Status::Ok, "{}", beside.text);
    let config = std::fs::read_to_string(run.tree.join("lib/vendor/.git/config"));
    assert_eq!(config.ok().as_deref(), Some("[core]\n"));
    Ok(())
}

/// Git on the host, with no configuration of anyone's.
fn git(at: &Path, line: &str) -> TestResult {
    let done = std::process::Command::new("git")
        .args(["-c", "protocol.file.allow=always", "-c", "user.name=t"])
        .args(["-c", "user.email=t@example.org"])
        .args(line.split(' '))
        .current_dir(at)
        .env("HOME", at)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .map_err(|e| e.to_string())?;
    let said = String::from_utf8_lossy(&done.stderr).into_owned();
    done.status
        .success()
        .then_some(())
        .ok_or(format!("git {line}: {said}"))
}

const COMMIT: &str = "git -c user.name=t -c user.email=t@example.org commit -q";

#[test]
fn what_a_command_makes_is_kept_only_where_git_does_not_ignore_it() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = built("nested-made")?;
    let ask =
        |line: &str| run.run_given(&call(line, serde_json::json!({"write": true})), &mut |_| {});
    for at in ["target/made", "made"] {
        let first = ask(&format!(
            "git init -q {at} && cd {at} && echo a > f && git add f && {COMMIT} -m one && echo went"
        ));
        assert!(first.text.starts_with("went\n"), "{at}: {}", first.text);
    }
    // Under an ignored folder the next command goes on, and is no violator.
    let later = ask(&format!(
        "cd target/made && echo b > f && {COMMIT} -am two && git log --oneline | wc -l"
    ));
    assert!(later.text.starts_with("2\n"), "{}", later.text);
    assert!(!later.text.contains("violation"), "{}", later.text);
    // Elsewhere it was there when the next command started.
    let kept = ask(&format!("cd made && echo b > f && {COMMIT} -am two"));
    for said in [
        "Read-only file system",
        "note: made/.git is read-only",
        "next: ",
    ] {
        assert!(kept.text.contains(said), "{said}: {}", kept.text);
    }
    Ok(())
}

#[test]
fn status_and_diff_work_in_a_submodule_a_worktree_and_a_nested_repository() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = built("nested-read")?;
    let tree = run.tree.clone();
    let source = tree.join("target/source");
    std::fs::create_dir_all(&source).map_err(|e| e.to_string())?;
    for (at, line) in [
        (&source, "init -q"),
        (&source, "commit -q --allow-empty -m one"),
        (&tree, "init -q"),
    ] {
        git(at, line)?;
    }
    std::fs::write(source.join("f"), "a\n").map_err(|e| e.to_string())?;
    git(&source, "add f")?;
    git(&source, "commit -q -m two")?;
    std::fs::write(tree.join("f"), "a\n").map_err(|e| e.to_string())?;
    git(&tree, "add f")?;
    git(&tree, "commit -q -m one")?;
    git(&tree, "submodule add -q ./target/source sub")?;
    git(&tree, "worktree add -q wt -b side")?;
    git(&tree, "init -q own")?;
    std::fs::write(tree.join("own/f"), "a\n").map_err(|e| e.to_string())?;
    git(&tree.join("own"), "add f")?;
    git(&tree.join("own"), "commit -q -m one")?;
    for write in [false, true] {
        for at in ["sub", "wt", "own"] {
            // A new time on every file makes Git want to write its index.
            std::fs::write(tree.join(at).join("f"), "a\n").map_err(|e| e.to_string())?;
            let line = format!(
                "cd {at} && git status --porcelain && git diff --stat && echo b >> /dev/null && echo went"
            );
            let args = serde_json::json!({"write": write});
            let said = run.run_given(&call(&line, args), &mut |_| {});
            assert!(
                said.text.starts_with("went\n"),
                "{at} {write}: {}",
                said.text
            );
        }
    }
    let changed = run.run_given(
        &call(
            "echo b >> own/f && git -C own diff --stat",
            serde_json::json!({"write": true}),
        ),
        &mut |_| {},
    );
    assert!(changed.text.contains("1 file changed"), "{}", changed.text);
    Ok(())
}

#[test]
fn a_bare_repository_and_a_named_git_directory_are_read_only() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = built("nested-bare")?;
    let tree = run.tree.clone();
    git(&tree, "init -q")?;
    git(&tree, "init -q --bare fixtures/bare.git")?;
    std::fs::create_dir_all(tree.join("store")).map_err(|why| why.to_string())?;
    git(&tree, "init -q --separate-git-dir=store/lib lib")?;
    for at in ["fixtures/bare.git", "store/lib"] {
        for line in [
            format!("echo x >> {at}/config"),
            format!("echo x > {at}/hooks/pre-commit"),
        ] {
            let args = serde_json::json!({"write": true});
            let said = run.run_given(&call(&line, args), &mut |_| {});
            assert!(
                said.text.contains("Read-only file system"),
                "{line}: {}",
                said.text
            );
        }
    }
    Ok(())
}

#[test]
fn what_cannot_be_renamed_is_said_with_why() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = built("nested-moved")?;
    repository(&run.tree.join("lib/vendor"), "target/\n", &run.tree)?;
    for (line, said) in [
        ("mv lib other", "note: lib holds a repository"),
        (
            "ln src/lib.rs lib/vendor/copy",
            "note: lib/vendor holds a repository",
        ),
    ] {
        let args = serde_json::json!({"write": true});
        let out = run.run_given(&call(line, args), &mut |_| {});
        assert!(out.text.contains(said), "{line}: {}", out.text);
    }
    Ok(())
}
