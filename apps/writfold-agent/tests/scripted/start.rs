//! A session that cannot start starts no turn: its policy cannot be read,
//! or there is no KB.
use super::*;

#[test]
fn a_policy_that_cannot_be_read_starts_no_turn() -> TestResult {
    let (_dir, kb, run) = owing_world("broken")?;
    put(
        &kb.join(".writfold/guards/broken.toml"),
        "schema = \"writfold-guard-rule/1\"\nid = \"broken\"\n",
    )?;
    let (text, code) = agent(&kb, &run, "s-broken")?;
    assert_ne!(code, 0, "{text}");
    assert!(
        text.contains("the session cannot start: the policy cannot be read"),
        "{text}"
    );
    assert!(text.contains("next: writfold kb lint"), "{text}");
    assert!(!text.contains("● Read("), "{text}");
    Ok(())
}

#[test]
fn a_missing_kb_starts_no_turn_and_names_the_place() -> TestResult {
    let (_dir, kb, run) = world("nokb")?;
    let gone = kb.join("no-such-kb");
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(&kb)
        .arg("--kb")
        .arg(&gone)
        .args(["--run", &run, "--session", "s-nokb", "--script"])
        .arg(script_of(&kb))
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert_ne!(out.status.code(), Some(0), "{text}");
    assert!(text.contains("no-such-kb"), "{text}");
    assert!(!text.contains("● Read("), "{text}");
    Ok(())
}

#[test]
fn a_run_that_cannot_be_resumed_starts_no_turn_and_says_what_to_run() -> TestResult {
    let (_dir, kb, _) = world("norun")?;
    let (text, code) = agent(&kb, "xyzzy-9", "s-norun")?;
    assert_ne!(code, 0, "{text}");
    assert!(
        text.contains("the session cannot start: run xyzzy-9 cannot be resumed"),
        "{text}"
    );
    assert!(text.contains("next: writfold kb runs"), "{text}");
    assert!(!text.contains("● Read("), "{text}");
    Ok(())
}

/// A session says which keys of the repository's own configuration name
/// programs, never their values, and says nothing for an ordinary
/// repository or one with Git LFS as it installs itself (#1440).
#[test]
fn a_session_starts_by_naming_the_keys_that_name_programs() -> TestResult {
    let (_dir, kb, run) = world("programs")?;
    for (key, value) in [
        ("filter.lfs.clean", "git-lfs clean -- %f"),
        ("filter.lfs.smudge", "git-lfs smudge -- %f"),
        ("filter.lfs.process", "git-lfs filter-process"),
        ("filter.lfs.required", "true"),
    ] {
        git(&kb, &["config", key, value])?;
    }
    let (text, code) = agent(&kb, &run, "s-ordinary")?;
    assert_eq!(code, 0, "{text}");
    assert!(!text.contains("names programs"), "{text}");
    git(&kb, &["config", "filter.x.smudge", "SECRET-VALUE"])?;
    let (text, _) = agent(&kb, &run, "s-named")?;
    let said = "a repository's Git configuration names programs, under: \"filter.x.smudge\"";
    assert!(text.contains(said), "{text}");
    assert!(!text.contains("SECRET-VALUE"), "{text}");
    // A work folder the session starts with is looked at too.
    let other = kb.with_file_name("other");
    std::fs::create_dir_all(&other)?;
    git(&other, &["init", "-q"])?;
    git(&other, &["config", "filter.y.clean", "OTHER-VALUE"])?;
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(&kb)
        .arg("--kb")
        .arg(&kb)
        .args(["--run", &run, "--session", "s-work", "--work"])
        .arg(std::fs::canonicalize(&other)?)
        .arg("--script")
        .arg(script_of(&kb))
        .output()?;
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("\"filter.y.clean\""), "{text}");
    assert!(!text.contains("OTHER-VALUE"), "{text}");
    Ok(())
}

#[test]
fn a_session_whose_journal_is_gone_is_missing_history_not_an_empty_run() -> TestResult {
    let (_dir, kb, run) = world("journal-gone")?;
    let (_, code) = agent(&kb, &run, "s-gone")?;
    assert_eq!(code, 0);
    let at = journal_of(&kb, "s-gone");
    std::fs::remove_file(&at)?;
    // The session ledger still holds what the session did: the journal's
    // absence is lost history, and nothing starts over it.
    let (said, code) = agent(&kb, &run, "s-gone")?;
    assert_ne!(code, 0, "{said}");
    assert!(
        said.contains("is missing, but the session ledger"),
        "{said}"
    );
    assert!(said.contains("its local history is lost"), "{said}");
    assert!(!at.exists(), "a journal was created over lost history");
    // A session id nothing has used is a new session, not an error.
    let (said, code) = agent(&kb, &run, "s-new")?;
    assert_eq!(code, 0, "{said}");
    Ok(())
}
