//! Cases 8 to 14 of sitting mail under stress (#1083).
use super::support::*;
use std::io::Write;
use std::time::{Duration, Instant};

/// Case 8 (`spec/HarnessInbox.tla`: `OneFate` + `native::absent::takes`
/// `unfit_never_taken`): a line over the bound, a line that is not UTF-8, and
/// a line that does not parse are skipped, counted, and named.
#[test]
fn case_08_unfit_lines_over_bound_bad_utf8_bad_json_skipped_counted_named() -> TestResult {
    let (_dir, kb, run) = world("c08")?;
    let cmd = "touch running.flag && while [ ! -f go.flag ]; do sleep 0.02; done && echo OK";
    let server = Loopback::start(vec![
        Step::now(sse_run("c8", cmd, true)),
        Step::now(sse_text("Done.")),
    ])?;
    let child = spawn_sitting(&kb, &run, "s-c08", &server.base, "Work.", &[])?;
    assert!(wait_until(Duration::from_secs(10), || {
        kb.join("running.flag").exists()
    }));
    let inbox = inbox_path(&kb, "s-c08");
    {
        let mut f = std::fs::OpenOptions::new().append(true).open(&inbox)?;
        let mut over = vec![b'\n'];
        over.extend_from_slice(&vec![b'x'; 4_200]);
        over.push(b'\n');
        f.write_all(&over)?;
        f.write_all(b"\n\xff\xfe invalid utf8\n")?;
        f.write_all(b"\n{broken-json\n")?;
        f.sync_data()?;
    }
    append_mail(&inbox, "m-good", "STILL_DELIVERED")?;
    assert!(wait_until(Duration::from_secs(10), || {
        read_fates(&journal_path(&kb, "s-c08"))
            .map(|f| f.iter().filter(|(_, o, _)| o == "skipped").count() >= 3)
            .unwrap_or(false)
    }));
    put(&kb.join("go.flag"), "1")?;
    let (out, exit) = collect_output(child.wait_with_output()?);
    assert_eq!(exit, 0, "{out}");
    let fates = read_fates(&journal_path(&kb, "s-c08"))?;
    let skipped: Vec<_> = fates.iter().filter(|(_, o, _)| o == "skipped").collect();
    assert_eq!(skipped.len(), 3, "{fates:?}");
    let reasons: String = skipped
        .iter()
        .filter_map(|(_, _, r)| r.as_deref())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(reasons.contains("4096-byte bound"), "{reasons}");
    assert!(reasons.contains("not valid UTF-8"), "{reasons}");
    assert!(reasons.contains("does not parse"), "{reasons}");
    assert!(
        fates
            .iter()
            .any(|(id, o, _)| id == "m-good" && o == "delivered"),
        "{fates:?}"
    );
    assert!(server.recorded()[1].contains("STILL_DELIVERED"));
    Ok(())
}

/// Case 9 (`spec/HarnessInbox.tla`: `OneFate`): a rule at `mail-deliver`
/// denies -> `refused`, with the rule's words.
#[test]
fn case_09_rule_at_mail_deliver_denies_with_rules_words() -> TestResult {
    let (_dir, kb, run) = world("c09")?;
    let rule = concat!(
        "schema = \"writfold-guard-rule/1\"\n",
        "id = \"block-mail-deliver\"\n",
        "event = \"pre-tool-use\"\n",
        "tools = [\"mail-deliver\"]\n",
        "require = [\"never\"]\n",
        "action = \"deny\"\n",
        "description = \"program mail forbidden by delivery guard\"\n",
    );
    put(&kb.join(".writfold/guards/block-mail-deliver.toml"), rule)?;
    let cmd = "touch running.flag && while [ ! -f go.flag ]; do sleep 0.02; done && echo OK";
    let server = Loopback::start(vec![
        Step::now(sse_run("c9", cmd, true)),
        Step::now(sse_text("Done.")),
    ])?;
    let child = spawn_sitting(&kb, &run, "s-c09", &server.base, "Work.", &[])?;
    assert!(wait_until(Duration::from_secs(10), || {
        kb.join("running.flag").exists()
    }));
    let kb_str = kb.display().to_string();
    let (said, code) = run_verb(
        &kb,
        &[
            "send",
            "s-c09",
            "--id",
            "m-deny",
            "--kb",
            &kb_str,
            "BLOCKED_TEXT",
        ],
        None,
    )?;
    assert_eq!(code, 0, "{said}");
    put(&kb.join("go.flag"), "1")?;
    let (out, exit) = collect_output(child.wait_with_output()?);
    assert_eq!(exit, 0, "{out}");
    let fates = read_fates(&journal_path(&kb, "s-c09"))?;
    let denied = fates
        .iter()
        .find(|(id, _, _)| id == "m-deny")
        .ok_or("missing fate for m-deny")?;
    assert_eq!(denied.1, "refused", "{denied:?}");
    let why = denied.2.as_deref().unwrap_or("");
    assert!(
        why.contains("program mail forbidden by delivery guard"),
        "missing rule words: {why}"
    );
    assert!(!server.recorded()[1].contains("BLOCKED_TEXT"));
    Ok(())
}

/// Case 10 (`spec/HarnessInbox.tla`: `OwnOnly` / inbox boundary): a contained
/// command of the sitting tries to write the inbox -> the file system is
/// read-only and nothing is forged.
#[test]
fn case_10_contained_command_cannot_write_inbox() -> TestResult {
    let (_dir, kb, run) = world("c10")?;
    let inbox = inbox_path(&kb, "s-c10");
    let forged = r#"{"schema":"writfold-inbox/1","kind":"mail","id":"m-forged","to":"main","text":"FORGED"}"#;
    let cmd = format!(
        "printf '\\n{forged}\\n' >> '{}' 2>&1 || echo WRITE_REFUSED",
        inbox.display()
    );
    let server = Loopback::start(vec![
        Step::now(sse_run("c10", &cmd, true)),
        Step::now(sse_text("Done.")),
    ])?;
    let child = spawn_sitting(&kb, &run, "s-c10", &server.base, "Try write.", &[])?;
    let (out, exit) = collect_output(child.wait_with_output()?);
    assert_eq!(exit, 0, "{out}");
    let reqs = server.recorded();
    assert_eq!(reqs.len(), 2);
    assert!(reqs[1].contains("WRITE_REFUSED"), "{}", reqs[1]);
    assert!(
        reqs[1].contains("Read-only file system") || reqs[1].contains("Permission denied"),
        "{}",
        reqs[1]
    );
    assert!(
        !reqs[1].contains("[mail from the calling program:"),
        "forged mail must never be delivered: {}",
        reqs[1]
    );
    let inbox_text = std::fs::read_to_string(&inbox)?;
    assert!(!inbox_text.contains("m-forged"), "{inbox_text}");
    Ok(())
}

/// Case 11 (`spec/HarnessInbox.tla`: `OwnOnly`, `OutsideNeverTaken`, mutants
/// `AnySession`, `TakeStale`): `send` to a session that ran at a terminal and
/// to one whose sitting is over -> not sent, exit 2 with `next:`.
#[test]
fn case_11_send_to_terminal_or_ended_session_refused_exit_2() -> TestResult {
    let (_dir, kb, run) = world("c11")?;
    let server = Loopback::start(vec![Step::now(sse_text("Done."))])?;
    let child = spawn_sitting(&kb, &run, "s-c11", &server.base, "Run once.", &[])?;
    let (out, exit) = collect_output(child.wait_with_output()?);
    assert_eq!(exit, 0, "{out}");
    let inbox = inbox_path(&kb, "s-c11");
    let before = std::fs::read(&inbox)?;
    let kb_str = kb.display().to_string();
    // 1. Ended driven sitting -> exit 2, nothing appended.
    let (said, code) = run_verb(&kb, &["send", "s-c11", "--kb", &kb_str, "after end"], None)?;
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("next:"), "{said}");
    assert_eq!(std::fs::read(&inbox)?, before);
    // 2. Non-main --to -> exit 2 naming #919, nothing appended.
    let (said, code) = run_verb(
        &kb,
        &[
            "send",
            "s-c11",
            "--to",
            "main/worker",
            "--kb",
            &kb_str,
            "hi",
        ],
        None,
    )?;
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("#919") && said.contains("next:"), "{said}");
    assert_eq!(std::fs::read(&inbox)?, before);
    // 3. Over 4,000 bytes (including via stdin `-`) -> exit 2 with `next:`.
    let huge = vec![b'a'; 4_001];
    let (said, code) = run_verb(&kb, &["send", "s-c11", "--kb", &kb_str, "-"], Some(&huge))?;
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("next:"), "{said}");
    assert_eq!(std::fs::read(&inbox)?, before);
    // 4. Session that ran at a terminal (even while locked) -> exit 2, nothing appended.
    let journal = journal_path(&kb, "s-c11");
    let text = std::fs::read_to_string(&journal)?;
    std::fs::write(
        &journal,
        text.replace(r#""no_operator":true"#, r#""no_operator":false"#),
    )?;
    let locked = std::fs::OpenOptions::new().append(true).open(&journal)?;
    locked.lock()?;
    let (said, code) = run_verb(
        &kb,
        &["send", "s-c11", "--kb", &kb_str, "to terminal"],
        None,
    )?;
    drop(locked);
    assert_eq!(code, 2, "{said}");
    assert!(
        said.contains("terminal") && said.contains("next:"),
        "{said}"
    );
    assert_eq!(std::fs::read(&inbox)?, before);
    Ok(())
}

/// Case 12 (`spec/HarnessInbox.tla`: `DataOnly`, mutant `Renew`): a message
/// renews neither the request allowance nor the `--seconds` bound.
#[test]
fn case_12_message_renews_neither_allowance_nor_seconds() -> TestResult {
    // Part A: request allowance (--requests 2) is identical with and without mail.
    let (_dir, kb, run) = world("c12-req")?;
    let cmd = "touch running.flag && while [ ! -f go.flag ]; do sleep 0.02; done && echo STEP1";
    let server = Loopback::start(vec![
        Step::now(sse_run("c12a", cmd, true)),
        Step::now(sse_run("c12b", "echo STEP2", false)),
        Step::now(sse_text("Should not reach step 3.")),
    ])?;
    let child = spawn_sitting(
        &kb,
        &run,
        "s-c12a",
        &server.base,
        "Keep going.",
        &["--requests", "2"],
    )?;
    assert!(wait_until(Duration::from_secs(10), || {
        kb.join("running.flag").exists()
    }));
    let kb_str = kb.display().to_string();
    let (said, code) = run_verb(
        &kb,
        &[
            "send",
            "s-c12a",
            "--id",
            "m-c12",
            "--kb",
            &kb_str,
            "Do not renew.",
        ],
        None,
    )?;
    assert_eq!(code, 0, "{said}");
    put(&kb.join("go.flag"), "1")?;
    let _ = child.wait_with_output()?;
    assert_eq!(
        server.recorded().len(),
        2,
        "allowance must stay capped at 2"
    );
    let journal = std::fs::read_to_string(journal_path(&kb, "s-c12a"))?;
    assert!(journal.contains(r#""out_of_requests":2"#), "{journal}");
    check_case_12_seconds()
}

fn check_case_12_seconds() -> TestResult {
    let (_dir2, kb2, run2) = world("c12-sec")?;
    let server2 = Loopback::start(vec![Step::now(sse_run(
        "c12s",
        "touch running.flag && sleep 30",
        true,
    ))])?;
    let started = Instant::now();
    let child2 = spawn_sitting(
        &kb2,
        &run2,
        "s-c12s",
        &server2.base,
        "Slow.",
        &["--seconds", "1"],
    )?;
    assert!(wait_until(Duration::from_secs(5), || {
        kb2.join("running.flag").exists()
    }));
    let _ = run_verb(
        &kb2,
        &[
            "send",
            "s-c12s",
            "--kb",
            &kb2.display().to_string(),
            "Ping.",
        ],
        None,
    );
    let (out2, exit2) = collect_output(child2.wait_with_output()?);
    let elapsed = started.elapsed();
    assert_ne!(exit2, 0, "{out2}");
    assert!(
        elapsed < Duration::from_secs(8),
        "--seconds 1 must end promptly even after mail (took {elapsed:?})"
    );
    Ok(())
}

/// Case 13 (`spec/HarnessInbox.tla`: `StopStops`, mutant `RunAfterStop`):
/// `stop` while a command runs ends the command and its descendants, ends the
/// turn `interrupted`, runs `session-end`, and writes the draft.
#[test]
fn case_13_stop_ends_command_and_descendants_interrupted_with_draft() -> TestResult {
    let (_dir, kb, run) = world("c13")?;
    let cmd = "sh -c 'exec 9>child.lock; flock -x 9; touch running.flag; sleep 60' & wait";
    let server = Loopback::start(vec![
        Step::now(sse_run("c13", cmd, true)),
        Step::now(sse_text("Must not run after stop.")),
    ])?;
    let child = spawn_sitting(&kb, &run, "s-c13", &server.base, "Run long.", &[])?;
    assert!(wait_until(Duration::from_secs(10), || {
        kb.join("running.flag").exists()
    }));
    // Confirm the descendant holds the file lock before stop.
    let lock_file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(kb.join("child.lock"))?;
    assert!(
        matches!(lock_file.try_lock(), Err(std::fs::TryLockError::WouldBlock)),
        "descendant should hold child.lock while running"
    );
    let kb_str = kb.display().to_string();
    let (stopped, code) = run_verb(&kb, &["stop", "s-c13", "--kb", &kb_str], None)?;
    assert_eq!(code, 0, "{stopped}");
    assert!(stopped.contains("stop taken"), "{stopped}");
    let (out, exit) = collect_output(child.wait_with_output()?);
    assert_eq!(exit, 1, "interrupted turn exits 1: {out}");
    assert_eq!(server.recorded().len(), 1, "no second request after stop");
    // Descendant process must be gone: the file lock it held is now free.
    assert!(
        wait_until(Duration::from_secs(3), || lock_file.try_lock().is_ok()),
        "descendant still holds child.lock after stop"
    );
    let draft_text = std::fs::read_to_string(draft_path(&kb, "s-c13"))?;
    let draft: serde_json::Value = serde_json::from_str(&draft_text)?;
    assert_eq!(draft["ended"], "interrupted", "{draft_text}");
    Ok(())
}

/// Case 14 (`spec/HarnessInbox.tla`: `OneFate` / monotonic journal rows):
/// `wait --after N` twice prints no row twice.
#[test]
fn case_14_wait_after_n_twice_prints_no_row_twice() -> TestResult {
    let (_dir, kb, run) = world("c14")?;
    let cmd = "touch running.flag && while [ ! -f go.flag ]; do sleep 0.02; done && echo OK";
    let server = Loopback::start(vec![
        Step::now(sse_run("c14", cmd, true)),
        Step::now(sse_text("Final answer.")),
    ])?;
    let child = spawn_sitting(&kb, &run, "s-c14", &server.base, "Work.", &[])?;
    assert!(wait_until(Duration::from_secs(10), || {
        kb.join("running.flag").exists()
    }));
    let kb_str = kb.display().to_string();
    // While running: --seconds 0 returns status immediately with exit 9.
    let (w1, c1) = run_verb(
        &kb,
        &[
            "wait",
            "s-c14",
            "--seconds",
            "0",
            "--after",
            "0",
            "--kb",
            &kb_str,
        ],
        None,
    )?;
    assert_eq!(c1, 9, "{w1}");
    assert!(w1.contains("state=running"), "{w1}");
    let row1 = parse_row_number(&w1)?;
    put(&kb.join("go.flag"), "1")?;
    let (out, exit) = collect_output(child.wait_with_output()?);
    assert_eq!(exit, 0, "{out}");
    // Second wait from row1 gets only newer rows and exits 0.
    let row1_str = row1.to_string();
    let (w2, c2) = run_verb(
        &kb,
        &["wait", "s-c14", "--after", &row1_str, "--kb", &kb_str],
        None,
    )?;
    assert_eq!(c2, 0, "{w2}");
    let row2 = parse_row_number(&w2)?;
    assert!(row2 >= row1, "{w1}\n---\n{w2}");
    // Calling wait --after row2 twice prints zero transcript rows both times.
    let row2_str = row2.to_string();
    for _ in 0..2 {
        let (again, c_again) = run_verb(
            &kb,
            &["wait", "s-c14", "--after", &row2_str, "--kb", &kb_str],
            None,
        )?;
        assert_eq!(c_again, 0, "{again}");
        let non_state: Vec<&str> = again
            .lines()
            .filter(|line| !line.starts_with("# session="))
            .collect();
        assert!(
            non_state.is_empty(),
            "duplicate rows printed: {non_state:?}"
        );
    }
    Ok(())
}

fn parse_row_number(output: &str) -> TestResult<usize> {
    let state = output
        .lines()
        .find(|line| line.starts_with("# session="))
        .ok_or_else(|| format!("missing state line: {output}"))?;
    let token = state
        .split_whitespace()
        .find_map(|word| word.strip_prefix("row="))
        .ok_or_else(|| format!("missing row= token: {state}"))?;
    Ok(token.parse()?)
}
