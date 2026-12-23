//! The mock demo's plain transcript: every enforcement point it shows.
#[test]
fn the_demo_transcript_shows_a_refusal_its_fix_and_recorded_results() -> std::io::Result<()> {
    let output = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .args(["--demo", "--once"])
        .output()?;
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{text}");
    let wanted = [
        "❯ Restore the 5 ms default and have a reviewer check it.",
        "● Read(src/config.rs)",
        "partial · L90-L95 · 178 lines left · ledger:read:src/config.rs",
        "✗ refused at pre-tool by rule guidelines-first",
        "owes  a whole read of docs/rust.md since the last cut",
        "rule  .writfold/guards/guidelines-first.toml",
        "next: read docs/rust.md",
        "● Edit(src/config.rs)",
        "✗ refused at stop",
        "rule finish-with-gates: step fix owes gate unit [open]",
        "next: kb gate run unit",
        "● Kb(gate run unit)",
        "● Spawn(tester)",
        "● Spawn(docs)",
        "● Spawn(reviewer)",
        "● unit is satisfied on this change and the three agree.",
    ];
    let mut rest: &str = &text;
    for line in wanted {
        let found = rest.find(line);
        assert!(found.is_some(), "missing, or out of order: {line}\n{text}");
        rest = rest.get(found.unwrap_or(0) + line.len()..).unwrap_or("");
    }
    Ok(())
}

#[test]
fn the_demo_takes_no_project_and_a_project_takes_no_demo() -> std::io::Result<()> {
    let both = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .args(["--demo", "--kb", "."])
        .output()?;
    assert!(!both.status.success());
    let neither =
        writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent")).output()?;
    assert!(!neither.status.success());
    Ok(())
}

#[test]
fn ascii_and_no_colour_print_no_escape_and_no_byte_over_0x7f() -> std::io::Result<()> {
    let output = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .args(["--demo", "--once"])
        .env("WRITFOLD_ASCII", "1")
        .env("NO_COLOR", "1")
        .output()?;
    assert!(output.status.success());
    assert!(!output.stdout.is_empty());
    assert!(
        output
            .stdout
            .iter()
            .all(|byte| byte.is_ascii() && *byte != 0x1b)
    );
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        text.contains("x refused at pre-tool by rule guidelines-first"),
        "{text}"
    );
    Ok(())
}
