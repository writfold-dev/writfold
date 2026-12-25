use super::*;
use std::process::Command;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn put(root: &Path, path: &str, text: &str) -> TestResult {
    let file = root.join(path);
    std::fs::create_dir_all(file.parent().ok_or("no parent")?)?;
    std::fs::write(file, text)?;
    Ok(())
}

fn run(root: &Path, args: &[&str]) -> TestResult {
    let done = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()?;
    done.status
        .success()
        .then_some(())
        .ok_or_else(|| String::from_utf8_lossy(&done.stderr).into_owned().into())
}

fn set(names: &[&str]) -> BTreeSet<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

/// A tree with each kind of folder Git lists as ignored.
fn tree() -> Result<Dir, Box<dyn std::error::Error>> {
    let root = Dir::new("ignored")?;
    run(&root, &["init", "-q"])?;
    let rules = "target/\n*.log\nbuild/\nsplit/*\n!split/keep.rs\n.writfold/\nkb/\nout/\n";
    put(&root, ".gitignore", rules)?;
    for path in [
        "target/a/f",
        "logs/a.log",
        "build/kept",
        "build/new",
        "split/z",
        "nest/target/y",
        "gen/.gitignore",
        "gen/x.o",
        ".venv/lib/x",
        "part/.gitignore",
        "part/x",
        ".writfold/store",
        "kb/note",
        "out/sub/f",
        "-dash:name/target/y",
        ":(glob)/target/y",
    ] {
        put(&root, path, "x\n")?;
    }
    put(&root, "gen/.gitignore", "*.o\n.gitignore\n")?;
    put(&root, ".venv/.gitignore", "# made by venv\n*\n")?;
    put(&root, "part/.gitignore", "*\n!x\n")?;
    run(&root, &["add", "-f", ".gitignore", "build/kept"])?;
    Ok(root)
}

#[test]
fn only_a_folder_git_ignores_whole_is_left_out() -> TestResult {
    let root = tree()?;
    let kb = root.join("kb");
    let want = [
        "target",
        ".venv",
        "out",
        "nest/target",
        "-dash:name/target",
        ":(glob)/target",
    ];
    let got = folders(&root, &kb).ok_or("no answer")?;
    let top: BTreeSet<PathBuf> = (got.iter())
        .filter(|folder| {
            !got.iter()
                .any(|over| over != *folder && folder.starts_with(over))
        })
        .cloned()
        .collect();
    assert_eq!(top, set(&want));
    // With the KB at the root there is nothing more to guard.
    let got = folders(&root, &root).ok_or("no answer")?;
    assert!(got.contains(Path::new("kb")) && !got.contains(Path::new(".writfold")));
    Ok(())
}

#[test]
fn no_repository_ignores_nothing_and_a_broken_one_is_no_answer() -> TestResult {
    let root = Dir::new("ignored-none")?;
    put(&root, ".gitignore", "target/\n")?;
    put(&root, "target/f", "x")?;
    assert_eq!(folders(&root, &root), Some(BTreeSet::new()));
    put(&root, ".git", "gitdir: /writfold-no-such-folder\n")?;
    assert_eq!(folders(&root, &root), None);
    Ok(())
}

#[test]
fn a_tree_below_the_top_of_its_repository_follows_the_same_rules() -> TestResult {
    let root = tree()?;
    put(&root, "sub/target/f", "x")?;
    put(&root, "sub/src/a.rs", "x")?;
    let sub = root.join("sub");
    assert_eq!(folders(&sub, &sub), Some(set(&["target"])));
    Ok(())
}

/// The law of what is left out (#955), over trees made from mixed rules: a
/// folder left out holds nothing tracked, Git ignores every file in it, and
/// ignores a file written there later.
#[test]
fn a_folder_left_out_holds_only_what_git_ignores_now_and_later() -> TestResult {
    const RULES: [&str; 12] = [
        "a/", "b", "*.o", "a/*", "!a/b/", "b/**", "**/c/", "!c/", "c/*.o", "*/", "!*/", "/a/b",
    ];
    const DIRS: [&str; 7] = ["a", "b", "c", "a/b", "a/c", "b/c", "a/b/c"];
    const FILES: [&str; 3] = ["x.o", "y.rs", "z"];
    let mut state = 0x9E37_79B9_u64;
    let mut pick = move |n: u64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (state >> 33) % n
    };
    let mut seen = 0;
    for round in 0..60 {
        let root = Dir::new(&format!("ignored-law-{round}"))?;
        run(&root, &["init", "-q"])?;
        let mut rules = |count| {
            let n = pick(count) + 1;
            (0..n)
                .map(|_| RULES[pick(12) as usize])
                .collect::<Vec<_>>()
                .join("\n")
        };
        let (top, deeper) = (rules(4), rules(2));
        put(&root, ".gitignore", &top)?;
        put(&root, "a/.gitignore", &deeper)?;
        for dir in DIRS {
            for file in FILES {
                if pick(3) == 0 {
                    let path = format!("{dir}/{file}");
                    put(&root, &path, "x")?;
                    if pick(6) == 0 {
                        run(&root, &["add", "-f", &path])?;
                    }
                }
            }
        }
        let left = folders(&root, &root).ok_or("no answer")?;
        for folder in &left {
            seen += 1;
            let name = folder.display().to_string();
            let what = format!("round {round}: {name} under {top:?} and {deeper:?}");
            let tracked = Command::new("git")
                .arg("-C")
                .arg(root.path())
                .args(["ls-files", "--", &name])
                .output()?;
            assert!(tracked.stdout.is_empty(), "tracked in {what}");
            // Git ignores what is there, and what a command writes later.
            put(&root, &format!("{name}/later.rs"), "x")?;
            put(&root, &format!("{name}/new/later.o"), "x")?;
            let others = Command::new("git")
                .arg("-C")
                .arg(root.path())
                .args(["ls-files", "--others", "--exclude-standard", "--", &name])
                .output()?;
            let others = String::from_utf8_lossy(&others.stdout);
            assert!(others.is_empty(), "{others:?} not ignored in {what}");
        }
    }
    assert!(seen > 30, "only {seen} folders were left out");
    Ok(())
}

/// A repository's own configuration names no program that is run and no
/// other file of rules, and cannot point Git at another work tree.
#[test]
fn the_repositorys_configuration_picks_nothing() -> TestResult {
    let root = tree()?;
    let ran = root.join("ran");
    let hook = root.join("hook.sh");
    std::fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\n", ran.display()))?;
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755))?;
    put(&root, "more-rules", "src/\n")?;
    put(&root, "src/a.rs", "x")?;
    let elsewhere = Dir::new("ignored-elsewhere")?;
    let hooked = hook.display().to_string();
    let rules = root.join("more-rules").display().to_string();
    let other = elsewhere.display().to_string();
    for (key, value) in [
        ("core.fsmonitor", hooked.as_str()),
        ("core.excludesFile", &rules),
        ("core.worktree", &other),
    ] {
        run(&root, &["config", key, value])?;
    }
    let got = folders(&root, &root).ok_or("no answer")?;
    assert!(got.contains(Path::new("target")), "{got:?}");
    assert!(!got.contains(Path::new("src")), "{got:?}");
    assert!(!ran.exists(), "the repository's program was run");
    Ok(())
}
