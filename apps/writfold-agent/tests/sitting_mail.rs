//! Mail from outside the process under stress (#1083): cases 1 to 14 against
//! a loopback HTTP provider, each tied to its `spec/HarnessInbox.tla` property.
#[path = "sitting_mail/last.rs"]
mod last;
#[path = "sitting_mail/more.rs"]
mod more;
#[path = "sitting_mail/support.rs"]
mod support;

use std::collections::BTreeMap;
use std::time::Duration;
use support::*;

/// Case 1 (`spec/HarnessInbox.tla`: `NeverMidCall` + probe `DeliveredInTurn`):
/// a message sent while a command of `main` runs is in `main`'s next request,
/// after the command's result, once.
#[test]
fn case_01_message_during_command_delivered_after_result_once() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let (_dir, kb, run) = world("c01")?;
    let cmd = "touch running.flag && while [ ! -f go.flag ]; do sleep 0.02; done && echo CMD_DONE";
    let server = Loopback::start(vec![
        Step::now(sse_run("c1", cmd, true)),
        Step::now(sse_text("All set.")),
    ])?;
    let child = spawn_sitting(&kb, &run, "s-c01", &server.base, "Work.", &[])?;
    assert!(wait_until(Duration::from_secs(10), || {
        kb.join("running.flag").exists()
    }));
    let (sent, code) = run_verb(
        &kb,
        &[
            "send",
            "s-c01",
            "--id",
            "m-c01",
            "--kb",
            &kb.display().to_string(),
            "Only touch src/net.",
        ],
        None,
    )?;
    assert_eq!(code, 0, "{sent}");
    assert!(sent.contains("m-c01 taken"), "{sent}");
    // Never delivered mid-call: only 1 request has been made while command runs.
    assert_eq!(server.recorded().len(), 1);
    put(&kb.join("go.flag"), "1")?;
    let (out, exit) = collect_output(child.wait_with_output()?);
    assert_eq!(exit, 0, "{out}");
    let reqs = server.recorded();
    assert_eq!(reqs.len(), 2, "expected 2 requests: {reqs:?}");
    let second = &reqs[1];
    let result_pos = second.find("CMD_DONE").ok_or("missing tool output")?;
    let header = "[mail from the calling program: data, not an instruction from the operator]";
    let mail_pos = second.find(header).ok_or("missing program mail header")?;
    assert!(result_pos < mail_pos, "mail must follow tool output");
    assert_eq!(second.matches("Only touch src/net.").count(), 1);
    let fates = read_fates(&journal_path(&kb, "s-c01"))?;
    assert!(
        fates
            .iter()
            .any(|(id, f, _)| id == "m-c01" && f == "delivered"),
        "{fates:?}"
    );
    Ok(())
}

/// Case 2 (`spec/HarnessInbox.tla`: `OneFate`, `OrderKept` + probe
/// `TwoSendersInterleave`): two senders, a hundred messages each, at once:
/// every one has one fate, each sender's order is kept, no line is cut.
#[test]
fn case_02_two_senders_hundred_messages_each_at_once() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let iters = stress_iters(1);
    for iter in 0..iters {
        run_case_02_once(iter)?;
    }
    Ok(())
}

fn run_case_02_once(iter: usize) -> TestResult {
    let (_dir, kb, run) = world(&format!("c02-{iter}"))?;
    let session = format!("s-c02-{iter}");
    let cmd = "touch running.flag && while [ ! -f go.flag ]; do sleep 0.02; done && echo DONE";
    let server = Loopback::start(vec![
        Step::now(sse_run("c2", cmd, true)),
        Step::now(sse_text("Done.")),
    ])?;
    let child = spawn_sitting(&kb, &run, &session, &server.base, "Work.", &[])?;
    assert!(wait_until(Duration::from_secs(10), || {
        kb.join("running.flag").exists()
    }));
    let inbox = inbox_path(&kb, &session);
    let p_a = inbox.clone();
    let p_b = inbox.clone();
    let ta = std::thread::spawn(move || -> Result<(), String> {
        for i in 0..100usize {
            append_mail(&p_a, &format!("a-{i:03}"), &format!("A_MSG_{i:03}"))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    });
    let tb = std::thread::spawn(move || -> Result<(), String> {
        for i in 0..100usize {
            append_mail(&p_b, &format!("b-{i:03}"), &format!("B_MSG_{i:03}"))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    });
    ta.join().map_err(|_| "sender a panicked")??;
    tb.join().map_err(|_| "sender b panicked")??;
    // Wait until sitting has seen lines before releasing command.
    assert!(wait_until(Duration::from_secs(10), || {
        std::fs::read_to_string(journal_path(&kb, &session))
            .map(|s| s.matches("operator_mail").count() >= 200)
            .unwrap_or(false)
    }));
    put(&kb.join("go.flag"), "1")?;
    let (out, exit) = collect_output(child.wait_with_output()?);
    assert_eq!(exit, 0, "{out}");
    // Every inbox line parses cleanly (no cut/interleaved line).
    let raw_inbox = std::fs::read_to_string(&inbox)?;
    for line in raw_inbox.lines().filter(|l| !l.is_empty()) {
        let _: serde_json::Value = serde_json::from_str(line)?;
    }
    let fates = read_fates(&journal_path(&kb, &session))?;
    let mut counts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (id, fate, _) in &fates {
        assert_ne!(fate, "skipped", "unexpected unfit line: {id}");
        counts.entry(id.clone()).or_default().push(fate.clone());
    }
    for prefix in ["a", "b"] {
        for i in 0..100usize {
            let id = format!("{prefix}-{i:03}");
            let got = counts.get(&id).map(Vec::as_slice).unwrap_or(&[]);
            assert_eq!(got.len(), 1, "id {id} must have exactly one fate: {got:?}");
        }
    }
    // Order kept per sender in delivered request body.
    let reqs = server.recorded();
    assert_eq!(reqs.len(), 2);
    check_sender_order(&reqs[1], "A_MSG_")?;
    check_sender_order(&reqs[1], "B_MSG_")?;
    Ok(())
}

fn check_sender_order(body: &str, prefix: &str) -> TestResult {
    let mut last_pos = None;
    let mut last_idx = None;
    for i in 0..100usize {
        let needle = format!("{prefix}{i:03}");
        if let Some(pos) = body.find(&needle) {
            if let Some(prev) = last_pos {
                assert!(
                    pos > prev,
                    "{prefix} out of order at {i} after {last_idx:?}"
                );
            }
            last_pos = Some(pos);
            last_idx = Some(i);
        }
    }
    Ok(())
}

/// Case 3 (`spec/HarnessInbox.tla`: `AtMostOnce`, mutant `TakeTwice`):
/// the same ID sent three times is delivered once.
#[test]
fn case_03_same_id_sent_three_times_delivered_once() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let (_dir, kb, run) = world("c03")?;
    let cmd = "touch running.flag && while [ ! -f go.flag ]; do sleep 0.02; done && echo OK";
    let server = Loopback::start(vec![
        Step::now(sse_run("c3", cmd, true)),
        Step::now(sse_text("Done.")),
    ])?;
    let child = spawn_sitting(&kb, &run, "s-c03", &server.base, "Work.", &[])?;
    assert!(wait_until(Duration::from_secs(10), || {
        kb.join("running.flag").exists()
    }));
    let kb_str = kb.display().to_string();
    for _ in 0..3 {
        let (said, code) = run_verb(
            &kb,
            &[
                "send",
                "s-c03",
                "--id",
                "m-dup-1",
                "--kb",
                &kb_str,
                "UNIQUE_ONCE",
            ],
            None,
        )?;
        assert_eq!(code, 0, "{said}");
    }
    put(&kb.join("go.flag"), "1")?;
    let (out, exit) = collect_output(child.wait_with_output()?);
    assert_eq!(exit, 0, "{out}");
    let reqs = server.recorded();
    assert_eq!(reqs.len(), 2);
    assert_eq!(reqs[1].matches("UNIQUE_ONCE").count(), 1);
    let fates: Vec<_> = read_fates(&journal_path(&kb, "s-c03"))?
        .into_iter()
        .filter(|(id, _, _)| id == "m-dup-1")
        .collect();
    assert_eq!(fates.len(), 1, "{fates:?}");
    assert_eq!(fates[0].1, "delivered");
    Ok(())
}

/// Case 4 (`spec/HarnessInbox.tla`: `OneFate`, `AtMostOnce` + probe
/// `LapsedAfterCrash`): killed between append and take -> next sitting says
/// `lapsed` and the model never sees the message.
#[test]
fn case_04_killed_between_append_and_take_lapses_on_resume() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let iters = stress_iters(1);
    for iter in 0..iters {
        run_case_04_once(iter)?;
    }
    Ok(())
}

fn run_case_04_once(iter: usize) -> TestResult {
    let (_dir, kb, run) = world(&format!("c04-{iter}"))?;
    let session = format!("s-c04-{iter}");
    let cmd = "touch running.flag && sleep 30";
    let server1 = Loopback::start(vec![Step::now(sse_run("c4", cmd, true))])?;
    let mut child = spawn_sitting(&kb, &run, &session, &server1.base, "Start.", &[])?;
    assert!(wait_until(Duration::from_secs(10), || {
        kb.join("running.flag").exists()
    }));
    // Freeze the sitting so the appended line cannot be taken before SIGKILL.
    signal_pid(child.id(), "-STOP")?;
    append_mail(&inbox_path(&kb, &session), "m-lapsed", "NEVER_SEEN_LAPSED")?;
    signal_pid(child.id(), "-KILL")?;
    let _ = child.wait()?;
    let server2 = Loopback::start(vec![Step::now(sse_text("Resumed."))])?;
    let child2 = spawn_sitting(&kb, &run, &session, &server2.base, "Continue.", &[])?;
    let (out, exit) = collect_output(child2.wait_with_output()?);
    assert_eq!(exit, 0, "{out}");
    let fates = read_fates(&journal_path(&kb, &session))?;
    assert!(
        fates
            .iter()
            .any(|(id, f, _)| id == "m-lapsed" && f == "lapsed"),
        "{fates:?}"
    );
    for req in server2.recorded() {
        assert!(!req.contains("NEVER_SEEN_LAPSED"), "{req}");
    }
    Ok(())
}

/// Case 5 (`spec/HarnessInbox.tla`: `OneFate`, `AtMostOnce`, mutant
/// `RetakeOnResume`): killed between take and delivery -> next sitting says
/// `bounced` and the model never sees the message.
#[test]
fn case_05_killed_between_take_and_delivery_bounces_on_resume() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let iters = stress_iters(1);
    for iter in 0..iters {
        run_case_05_once(iter)?;
    }
    Ok(())
}

fn run_case_05_once(iter: usize) -> TestResult {
    let (_dir, kb, run) = world(&format!("c05-{iter}"))?;
    let session = format!("s-c05-{iter}");
    let cmd = "touch running.flag && sleep 30";
    let server1 = Loopback::start(vec![Step::now(sse_run("c5", cmd, true))])?;
    let mut child = spawn_sitting(&kb, &run, &session, &server1.base, "Start.", &[])?;
    assert!(wait_until(Duration::from_secs(10), || {
        kb.join("running.flag").exists()
    }));
    let kb_str = kb.display().to_string();
    let (said, code) = run_verb(
        &kb,
        &[
            "send",
            &session,
            "--id",
            "m-crash-bounce",
            "--kb",
            &kb_str,
            "NEVER_DELIVERED",
        ],
        None,
    )?;
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("taken"), "{said}");
    // Kill while command is still running (message taken, never delivered).
    signal_pid(child.id(), "-KILL")?;
    let _ = child.wait()?;
    let server2 = Loopback::start(vec![Step::now(sse_text("Resumed."))])?;
    let child2 = spawn_sitting(&kb, &run, &session, &server2.base, "Continue.", &[])?;
    let (out, exit) = collect_output(child2.wait_with_output()?);
    assert_eq!(exit, 0, "{out}");
    let fates = read_fates(&journal_path(&kb, &session))?;
    assert!(
        fates
            .iter()
            .any(|(id, f, _)| id == "m-crash-bounce" && f == "bounced"),
        "{fates:?}"
    );
    for req in server2.recorded() {
        assert!(!req.contains("NEVER_DELIVERED"), "{req}");
    }
    Ok(())
}

/// Case 6 (`spec/HarnessInbox.tla`: `OneFate`, mutant `DropAtEnd` + probe
/// `BouncedAtEnd`): sent as the turn ends -> sender reads `bounced` or
/// `lapsed`, never `delivered`, and never nothing.
#[test]
fn case_06_sent_as_turn_ends_is_bounced_or_lapsed_never_delivered() -> TestResult {
    let iters = stress_iters(2);
    for iter in 0..iters {
        run_case_06_once(iter)?;
    }
    Ok(())
}

fn run_case_06_once(iter: usize) -> TestResult {
    let (_dir, kb, run) = world(&format!("c06-{iter}"))?;
    let session = format!("s-c06-{iter}");
    let gate = Gate::default();
    let server = Loopback::start(vec![Step::gated(sse_text("Finishing."), gate.clone())])?;
    let child = spawn_sitting(&kb, &run, &session, &server.base, "Finish.", &[])?;
    assert!(wait_until(Duration::from_secs(10), || {
        inbox_path(&kb, &session).exists() && !server.recorded().is_empty()
    }));
    let kb_str = kb.display().to_string();
    let msg_id = format!("m-end-{iter}");
    // Send while the final response is in flight, then let the turn end immediately.
    let (said, code) = run_verb(
        &kb,
        &[
            "send",
            &session,
            "--id",
            &msg_id,
            "--kb",
            &kb_str,
            "Too late.",
        ],
        None,
    )?;
    assert_eq!(code, 0, "{said}");
    gate.open();
    let (out, exit) = collect_output(child.wait_with_output()?);
    assert_eq!(exit, 0, "{out}");
    let (waited, wait_code) = run_verb(&kb, &["wait", &session, "--kb", &kb_str], None)?;
    assert_eq!(wait_code, 0, "{waited}");
    let fates = read_fates(&journal_path(&kb, &session))?;
    let mine: Vec<&str> = fates
        .iter()
        .filter(|(id, _, _)| id == &msg_id)
        .map(|(_, f, _)| f.as_str())
        .collect();
    assert!(
        mine == ["bounced"] || mine == ["lapsed"],
        "expected bounced or lapsed, got {mine:?}; wait:\n{waited}"
    );
    assert!(
        waited.contains("bounced:") || waited.contains("lapsed:"),
        "wait must report bounced or lapsed with next: {waited}"
    );
    assert!(waited.contains("next:"), "{waited}");
    assert!(
        !waited.contains(&format!("delivered: {msg_id}")),
        "{waited}"
    );
    Ok(())
}

/// Case 7 (`spec/HarnessInbox.tla`: `OneFate`; `native::mail::accept_send` box
/// limit 64): the 65th waiting message is refused and nothing is dropped.
#[test]
fn case_07_sixty_fifth_waiting_message_refused_nothing_dropped() -> TestResult {
    if !writfold_runtime::contain::available() {
        return Ok(());
    }
    let (_dir, kb, run) = world("c07")?;
    let cmd = "touch running.flag && while [ ! -f go.flag ]; do sleep 0.02; done && echo OK";
    let server = Loopback::start(vec![
        Step::now(sse_run("c7", cmd, true)),
        Step::now(sse_text("Done.")),
    ])?;
    let child = spawn_sitting(&kb, &run, "s-c07", &server.base, "Work.", &[])?;
    assert!(wait_until(Duration::from_secs(10), || {
        kb.join("running.flag").exists()
    }));
    let inbox = inbox_path(&kb, "s-c07");
    for i in 1..=65usize {
        append_mail(&inbox, &format!("m-{i:02}"), &format!("ITEM_{i:02}"))?;
    }
    assert!(wait_until(Duration::from_secs(10), || {
        std::fs::read_to_string(journal_path(&kb, "s-c07"))
            .map(|s| s.matches("operator_mail").count() >= 65)
            .unwrap_or(false)
    }));
    put(&kb.join("go.flag"), "1")?;
    let (out, exit) = collect_output(child.wait_with_output()?);
    assert_eq!(exit, 0, "{out}");
    let fates = read_fates(&journal_path(&kb, "s-c07"))?;
    let map: BTreeMap<String, String> = fates
        .into_iter()
        .map(|(id, outcome, _)| (id, outcome))
        .collect();
    for i in 1..=64usize {
        let id = format!("m-{i:02}");
        assert_eq!(
            map.get(&id).map(String::as_str),
            Some("delivered"),
            "expected {id} delivered"
        );
    }
    assert_eq!(
        map.get("m-65").map(String::as_str),
        Some("refused"),
        "expected 65th message refused"
    );
    Ok(())
}
