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
