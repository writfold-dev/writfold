//! `kb stale` and `kb check` through the whole binary (#1280): in a turn
//! that only reads, a checker starts in the sandbox, where it writes
//! nothing; one that declares the network and holds none is not started.
//! The checkers are shell scripts; no real network.
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use writfold_runtime::testdir::Dir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

/// A checker that leaves a mark beside the KB's files, if it can, and says
/// every token is fresh.
fn checker(bin: &Path, name: &str, kind: &str) -> TestResult {
    let file = bin.join(format!("writfold-check-{name}"));
    put(
        &file,
        &format!(
            "#!/bin/sh\n(: > ran-{name}) 2>/dev/null\nwhile IFS= read -r line; do\n  id=$(printf '%s' \"$line\" | sed -n 's/.*\"id\":\"\\([^\"]*\\)\".*/\\1/p')\n  case \"$line\" in\n  *'\"op\":\"describe\"'*) echo '{{\"v\":1,\"name\":\"{name}\",\"version\":\"1\",\"kinds\":[\"{kind}\"],\"ops\":[\"check\"],\"token_versions\":[1]}}' ;;\n  *) echo \"{{\\\"v\\\":1,\\\"id\\\":\\\"$id\\\",\\\"status\\\":\\\"changed\\\",\\\"detail\\\":\\\"asked {name}\\\"}}\" ;;\n  esac\ndone\n"
        ),
    )?;
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))?;
    Ok(())
}

fn declared(kind: &str, checker: &str, more: &str) -> String {
    format!(
        "schema = \"writfold-source/1\"\nkind = \"{kind}\"\nfreshness = \"checked\"\nchecker = \"{checker}\"\nfields = [\"id\"]\n{more}"
    )
}

fn world(name: &str) -> TestResult<(Dir, PathBuf, PathBuf)> {
    let dir = Dir::new(&format!("checkers-{name}"))?;
    let (kb, bin) = (dir.join("kb"), dir.join("bin"));
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    put(
        &kb.join(".writfold/sources/page.toml"),
        &declared("page", "local", ""),
    )?;
    put(
        &kb.join(".writfold/sources/link.toml"),
        &declared("link", "remote", "network = \"allowed\"\n"),
    )?;
    put(
        &kb.join("notes.md"),
        "A claim. \u{27e6}cite kind=page id=1 seen=2026-01-01T00:00Z\u{27e7}\nAnother. \u{27e6}cite kind=link id=2 seen=2026-01-01T00:00Z\u{27e7}\n",
    )?;
    for args in [
        &["init", "-q"][..],
        &["add", "-A"],
        &["commit", "-q", "-m", "fixture"],
    ] {
        let ok = writfold_runtime::testdir::command("git")
            .arg("-C")
            .arg(&kb)
            .args(["-c", "user.email=t@example.invalid", "-c", "user.name=t"])
            .args(args)
            .status()?
            .success();
        assert!(ok, "git {args:?}");
    }
    checker(&bin, "local", "page")?;
    checker(&bin, "remote", "link")?;
    Ok((dir, std::fs::canonicalize(&kb)?, bin))
}

/// What the `kb` call of `line` answered, in a turn that only reads.
fn asked(kb: &Path, bin: &Path, line: &str) -> TestResult<String> {
    let home = kb.with_extension("home");
    std::fs::create_dir_all(&home)?;
    let file = kb.with_extension("script.json");
    put(
        &file,
        &format!(
            "{{\"prompt\": \"Look.\", \"turns\": [[{{\"call\": {{\"tool\": \"kb\", \"kind\": \"kb\", \"subject\": \"{line}\", \"args\": \"\"}}}}], [\"done\"]]}}"
        ),
    )?;
    let path = std::env::var_os("PATH").unwrap_or_default();
    // `bin` stands first, so what it holds is what is found.
    let path =
        std::env::join_paths(std::iter::once(bin.to_owned()).chain(std::env::split_paths(&path)))?;
    let journal = kb.join(".git/writfold/journal/session-s-1.jsonl");
    let before = std::fs::read_to_string(&journal).unwrap_or_default();
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("HOME", &home)
        .env("PATH", path)
        .current_dir(kb)
        .arg("--kb")
        .arg(kb)
        .args(["--session", "s-1", "--script"])
        .arg(&file)
        .output()?;
    let said =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    let journal = std::fs::read_to_string(&journal)?;
    Ok(said + journal.strip_prefix(&before).unwrap_or(&journal))
}

#[test]
fn a_turn_that_only_reads_starts_no_checker_outside_the_sandbox() -> TestResult {
    let (_dir, kb, bin) = world("stale")?;
    let said = asked(&kb, &bin, "stale")?;
    assert!(!kb.join("ran-local").exists(), "it wrote: {said}");
    assert!(!kb.join("ran-remote").exists(), "it was started: {said}");
    assert!(
        said.contains("writfold-check-remote: from the stored verdicts"),
        "{said}"
    );
    if writfold_runtime::contain::available() {
        assert!(said.contains("asked local"), "the fresh verdict: {said}");
        assert!(!said.contains("asked remote"), "{said}");
        assert!(
            said.contains("its verdicts are shown and not stored"),
            "{said}"
        );
        assert!(said.contains("0 of them not what is stored"), "{said}");
        // A later reader has no verdict of that run.
        let later = asked(&kb, &bin, "stale --cached")?;
        assert!(!later.contains("asked local"), "it was stored: {later}");
    } else {
        assert!(
            said.contains("writfold-check-local: from the stored verdicts"),
            "{said}"
        );
    }
    Ok(())
}

#[test]
fn kb_check_names_the_checkers_it_did_not_start() -> TestResult {
    let (_dir, kb, bin) = world("check")?;
    let said = asked(&kb, &bin, "check")?;
    assert!(
        said.contains("writfold-check-remote: from the stored verdicts"),
        "{said}"
    );
    assert!(!kb.join("ran-remote").exists(), "{said}");
    Ok(())
}

/// The line of a checker not started names the step that asks it, and one in
/// a folder the session can write is said to be left out, not absent.
#[test]
fn a_checker_the_session_could_have_written_is_said_to_be_left_out() -> TestResult {
    let (_dir, kb, bin) = world("within")?;
    let said = asked(&kb, &bin, "stale")?;
    assert!(
        said.contains("`writfold kb stale` in your own terminal asks it"),
        "{said}"
    );
    let within = kb.join("tools");
    checker(&within, "local", "page")?;
    checker(&within, "remote", "link")?;
    let said = asked(&kb, &within, "stale")?;
    let left = format!(
        "writfold-check-local was left out: its folder {} is one a session can write",
        within.display()
    );
    assert!(said.contains(&left), "{said}");
    assert!(!said.contains("asked local"), "{said}");
    Ok(())
}
