//! `--at COMMIT` through the real binary (#43): a read verb answers from
//! the KB as it was at a commit, read from Git's objects. The work tree,
//! Git's index and the KB's own index file are left as they were; an
//! unknown commit, or one before the KB existed, is a refusal (exit 3),
//! never today's answer; a write verb, or `stale`, refuses the flag; and
//! no citation verdict is shown as of a commit (law A), even where today's
//! answer shows one.
use std::path::{Path, PathBuf};
use std::process::Command;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Demo(PathBuf);

impl Drop for Demo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn sh(dir: &Path, demo: &Demo, script: &str) -> Result<(String, i32)> {
    let path = format!(
        "{}:{}",
        demo.0.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = Command::new("sh")
        .args(["-c", script])
        .current_dir(dir)
        .env("PATH", path)
        .env("DEMO", &demo.0)
        .env("HOME", demo.0.join("home"))
        .env("XDG_CONFIG_HOME", demo.0.join("home"))
        .env("TMPDIR", demo.0.join("tmp"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .env_remove("WRITFOLD_KB")
        .env_remove("WRITFOLD_KB_REPOS")
        .env_remove("WRITFOLD_SESSION")
        .env_remove("CLAUDE_ENV_FILE")
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    Ok((text, out.status.code().unwrap_or(-1)))
}

/// A KB in its own repository with two commits: `v1` holds one decision
/// citing a mapped source repository; the second retitles it and adds a
/// second record. The cited line has since changed, and today's check
/// (`stale`) says so.
fn demo(name: &str) -> Result<Demo> {
    let dir = std::env::temp_dir().join(format!("writfold-at-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let d = Demo(dir.clone());
    for sub in ["bin", "home", "tmp"] {
        std::fs::create_dir_all(dir.join(sub))?;
    }
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_writfold"), dir.join("bin/writfold"))?;
    let setup = r#"set -e
mkdir -p "$DEMO/src/alpha" && cd "$DEMO/src/alpha" && git init -q -b main
echo 'fn alpha() {}' > f1.rs && git add -A && git commit -qm c1
mkdir -p "$DEMO/harbor/docs/research" && cd "$DEMO/harbor" && git init -q -b main
git commit -q --allow-empty -m before
git tag before
writfold kb init >/dev/null
cite=$(printf '⟦cite kind=code repo=alpha url=https://example.invalid/alpha.git rev=%s path=f1.rs L=1-1 blob=%s⟧' \
  "$(git -C "$DEMO/src/alpha" rev-parse HEAD)" "$(git -C "$DEMO/src/alpha" rev-parse HEAD:f1.rs)")
printf '# Batch ledger writes\n\nWe batch ledger writes. %s\n' "$cite" > docs/research/batch-writes.md
git add -A && git commit -qm v1 && git tag v1
printf '# Stream ledger writes\n\nWe stream ledger writes now. %s\n' "$cite" > docs/research/batch-writes.md
printf '# Retry queue\n\nA retry queue for failed writes.\n' > docs/research/retry-queue.md
git add -A && git commit -qm v2
mkdir -p .git/writfold && printf 'alpha %s\n' "$DEMO/src/alpha/.git" > .git/writfold/repos
cd "$DEMO/src/alpha" && echo 'fn beta() {}' > f1.rs && git commit -qam c2
cd "$DEMO/harbor" && { writfold kb stale >/dev/null || true; }
"#;
    let (text, exit) = sh(&dir, &d, setup)?;
    assert_eq!(exit, 0, "{text}");
    Ok(d)
}

/// What the answer's process left behind: Git's view of the work tree, the
/// index file's bytes and the scratch directory's entries.
fn traces(kb: &Path, d: &Demo) -> Result<(String, Vec<u8>, usize)> {
    let (status, _) = sh(kb, d, "git status --porcelain=v1 --untracked-files=all")?;
    let mut index = Vec::new();
    for entry in std::fs::read_dir(kb.join(".git/writfold"))? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "sqlite") {
            index = std::fs::read(path)?;
        }
    }
    let scratch = std::fs::read_dir(d.0.join("tmp"))?.count();
    Ok((status, index, scratch))
}

#[test]
fn a_read_verb_answers_as_of_a_commit_and_touches_nothing() -> Result {
    let d = demo("read")?;
    let kb = d.0.join("harbor");
    let before = traces(&kb, &d)?;
    let (then, exit) = sh(&kb, &d, "writfold kb find ledger --at v1")?;
    assert_eq!(exit, 0, "{then}");
    assert!(then.contains("Batch ledger writes"), "{then}");
    assert!(!then.contains("Stream ledger writes"), "{then}");
    let (short, _) = sh(&kb, &d, "git rev-parse --short=12 v1")?;
    let short = short.trim();
    assert!(then.contains(&format!("kb={short} index=at ")), "{then}");
    assert!(then.contains(&format!("# note: as of {short}: ")), "{then}");
    // A record added later is not there as of the commit before it; a
    // relative name resolves like any other.
    let (earlier, _) = sh(&kb, &d, "writfold kb find retry --at HEAD~1")?;
    assert!(!earlier.contains("Retry queue"), "{earlier}");
    // JSON: the same pin and index words.
    let (out, _) = sh(&kb, &d, "writfold kb find ledger --at v1 --json")?;
    let answer: serde_json::Value = serde_json::from_str(out.trim())?;
    assert_eq!(answer["trailer"]["index"], "at", "{out}");
    assert_eq!(answer["trailer"]["kb"], short, "{out}");
    assert_eq!(traces(&kb, &d)?, before, "an --at answer changed something");

    // Today's answers, for contrast.
    let (now, _) = sh(&kb, &d, "writfold kb find ledger")?;
    assert!(now.contains("Stream ledger writes"), "{now}");
    let (now, _) = sh(&kb, &d, "writfold kb find retry")?;
    assert!(now.contains("Retry queue"), "{now}");
    Ok(())
}

#[test]
fn no_citation_verdict_is_shown_as_of_a_commit() -> Result {
    let d = demo("law-a")?;
    let kb = d.0.join("harbor");
    // Today the checked citation shows its verdict.
    let lines = [
        "writfold kb brief docs",
        "writfold kb context project:docs",
        "writfold kb impact code:alpha:f1.rs",
    ];
    for line in lines {
        let (now, _) = sh(&kb, &d, line)?;
        assert!(now.contains("!changed"), "{line}: {now}");
    }
    // As of HEAD (the same files) it shows none: the verdict was judged
    // against today's snapshot of the cited repository, not at the commit
    // asked about; this machine's cached check is not read (committed
    // receipts: `kb_at_receipts.rs`).
    for line in lines {
        let (then, _) = sh(&kb, &d, &format!("{line} --at HEAD"))?;
        assert!(then.contains("index=at"), "{line}: {then}");
        assert!(!then.contains("changed"), "{line}: {then}");
        assert!(!then.contains("stale="), "{line}: {then}");
        assert!(
            then.contains("no citation verdict is shown"),
            "{line}: {then}"
        );
    }
    Ok(())
}

#[test]
fn an_unknown_commit_or_an_earlier_one_is_refused() -> Result {
    let d = demo("refused")?;
    let kb = d.0.join("harbor");
    let (text, exit) = sh(&kb, &d, "writfold kb find ledger --at no-such-commit")?;
    assert_eq!(exit, 3, "{text}");
    assert!(
        text.contains("--at no-such-commit names no commit"),
        "{text}"
    );
    assert!(!text.contains("ledger writes"), "{text}");
    let (text, exit) = sh(&kb, &d, "writfold kb brief --at before")?;
    assert_eq!(exit, 3, "{text}");
    assert!(text.contains("it did not exist there"), "{text}");
    Ok(())
}

#[test]
fn a_verb_that_is_not_a_read_refuses_the_flag() -> Result {
    let d = demo("verbs")?;
    let kb = d.0.join("harbor");
    for line in [
        "writfold kb stale --at v1",
        "writfold kb timeline project:docs --at v1",
        "writfold kb checkpoint --new-run --project docs --task t --note n --at v1",
    ] {
        let (text, exit) = sh(&kb, &d, line)?;
        assert_eq!(exit, 1, "{line}: {text}");
        assert!(
            text.contains("--at applies to brief, context"),
            "{line}: {text}"
        );
    }
    for line in [
        "writfold kb find --where state:active --at v1",
        "writfold kb find --each ledger retry --at v1",
    ] {
        let (text, exit) = sh(&kb, &d, line)?;
        assert_eq!(exit, 1, "{line}: {text}");
        assert!(
            text.contains("--at does not apply to find --where"),
            "{line}: {text}"
        );
    }
    let (help, _) = sh(&kb, &d, "writfold kb why --help")?;
    assert!(help.contains("--at <COMMIT>"), "{help}");
    Ok(())
}
