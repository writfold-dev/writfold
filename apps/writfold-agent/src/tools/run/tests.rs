//! The contained command against canaries: no write without a grant, never
//! to `.git` or `.writfold/`, the home directory hidden, no network unless
//! granted, every descendant stopped at the timeout, and an exit that is
//! never a gate result. Skipped where containment is unavailable, which is
//! exactly where `run` refuses.
use super::*;
use writfold_harness::id::{AgentId, CallId};

type TestResult = Result<(), String>;

fn tree(name: &str) -> Result<PathBuf, String> {
    let at = std::env::temp_dir().join(format!("writfold-run-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&at);
    for dir in ["src", ".git", ".writfold"] {
        std::fs::create_dir_all(at.join(dir)).map_err(|e| e.to_string())?;
    }
    std::fs::write(at.join(".git/HEAD"), "ref: refs/heads/main\n").map_err(|e| e.to_string())?;
    std::fs::canonicalize(&at).map_err(|e| e.to_string())
}

fn tool(name: &str) -> Result<Run, String> {
    let tree = tree(name)?;
    Ok(Run {
        kb: tree.clone(),
        tree,
        held: crate::tools::SESSION_GRANTS,
        seen: Seen::default(),
        retained: crate::tools::Retained::default(),
        stops: Arc::default(),
        known: Default::default(),
        roots: Default::default(),
    })
}

fn call(line: &str, args: serde_json::Value) -> Call {
    Call {
        id: CallId(1),
        agent: AgentId::MAIN,
        tool: "run".into(),
        kind: Kind::Shell,
        subject: line.into(),
        args: args.to_string(),
    }
}

fn contained() -> bool {
    let here = sandbox::available();
    if !here {
        eprintln!("containment is unavailable here; run refuses, so these canaries are skipped");
    }
    here
}

#[test]
fn nothing_is_written_without_a_grant_and_never_to_git_or_writfold() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("write")?;
    let denied = run.run(
        &call("echo x > src/new.rs", serde_json::json!({})),
        &mut |_| {},
    );
    assert!(!run.tree.join("src/new.rs").exists(), "{}", denied.text);
    assert!(
        denied.text.contains("changed nothing on disk"),
        "{}",
        denied.text
    );
    let wrote = run.run(
        &call("echo x > src/new.rs", serde_json::json!({"write": true})),
        &mut |_| {},
    );
    assert!(run.tree.join("src/new.rs").exists(), "{}", wrote.text);
    assert!(
        wrote.text.contains("changed 1: src/new.rs"),
        "{}",
        wrote.text
    );
    assert_eq!(run.seen.generation(&run.tree.join("src/new.rs")), 1);
    let line = "echo x > .git/HEAD; echo y > .writfold/policy.toml";
    let reserved = run.run(&call(line, serde_json::json!({"write": true})), &mut |_| {});
    let head = std::fs::read_to_string(run.tree.join(".git/HEAD")).map_err(|e| e.to_string())?;
    assert_eq!(head, "ref: refs/heads/main\n", "{}", reserved.text);
    assert!(
        !run.tree.join(".writfold/policy.toml").exists(),
        "{}",
        reserved.text
    );
    Ok(())
}

#[test]
fn the_home_directory_is_hidden_and_the_network_needs_a_grant() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("home")?;
    let home = std::env::var("HOME").map_err(|e| e.to_string())?;
    let listed = run.run(
        &call(&format!("ls -A {home} | wc -l"), serde_json::json!({})),
        &mut |_| {},
    );
    assert!(listed.text.starts_with("0\n"), "{}", listed.text);
    let net = run.run(
        &call("true", serde_json::json!({"network": true, "why": "fetch"})),
        &mut |_| {},
    );
    assert_eq!(net.status, Status::Error);
    assert!(net.text.contains("no network grant"), "{}", net.text);
    Ok(())
}

#[test]
fn every_rung_above_standing_needs_a_reason_and_an_approval_that_is_not_wired() -> TestResult {
    let run = tool("ladder")?;
    let ask = |args: serde_json::Value| run.run(&call("true", args), &mut |_| {});
    for args in [
        serde_json::json!({"network": true}),
        serde_json::json!({"read": ["/usr"]}),
        serde_json::json!({"outside": true}),
    ] {
        let why = ask(args);
        assert_eq!(why.status, Status::Error);
        assert!(
            why.text.contains("needs \"why\"") && why.text.contains("next:"),
            "{}",
            why.text
        );
    }
    for (args, wanted) in [
        (
            serde_json::json!({"read": ["/usr"], "why": "look"}),
            "names folders",
        ),
        (
            serde_json::json!({"write": ["/tmp"], "why": "look"}),
            "names folders",
        ),
        (
            serde_json::json!({"outside": true, "why": "no bwrap"}),
            "outside the sandbox",
        ),
    ] {
        let refused = ask(args);
        assert_eq!(refused.status, Status::Error);
        assert!(refused.text.contains(wanted), "{}", refused.text);
        assert!(
            refused.text.contains("approval of this exact call"),
            "{}",
            refused.text
        );
        assert!(refused.text.contains("next:"), "{}", refused.text);
    }
    Ok(())
}

#[test]
fn a_folder_an_approval_adds_is_bound_read_only_or_writable_as_asked() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("bind")?;
    let named = |what: &str| -> Result<PathBuf, String> {
        let at =
            std::env::temp_dir().join(format!("writfold-folder-{}-{what}", std::process::id()));
        std::fs::create_dir_all(&at).map_err(|e| e.to_string())?;
        std::fs::write(at.join("there"), "x\n").map_err(|e| e.to_string())?;
        std::fs::canonicalize(at).map_err(|e| e.to_string())
    };
    let (look, change) = (named("look")?, named("change")?);
    let more = sandbox::Folders {
        read: vec![look.clone()],
        write: vec![change.clone()],
    };
    let line = format!(
        "cat {l}/there; echo y > {l}/new; echo z > {c}/new; cat {c}/new",
        l = look.display(),
        c = change.display()
    );
    let mut command = sandbox::command(
        &run.tree,
        &run.kb,
        &line,
        (false, false),
        (&more, &Default::default()),
    );
    let out = command.output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(text.starts_with("x\n") && text.ends_with("z\n"), "{text}");
    assert!(!look.join("new").exists(), "a read-only folder was written");
    assert!(change.join("new").exists());
    assert!(sandbox::resolve("relative/dir", None).is_err());
    assert!(sandbox::resolve("/usr/../etc", None).is_err());
    assert!(sandbox::resolve("/", None).is_err());
    Ok(())
}

#[test]
fn a_timeout_stops_every_descendant_and_an_exit_is_never_a_gate_result() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("timeout")?;
    let line = "sleep 4243 & sleep 4243; echo never";
    let slow = run.run(
        &call(line, serde_json::json!({"timeout_s": 1})),
        &mut |_| {},
    );
    assert_eq!(slow.status, Status::Error);
    assert!(
        slow.text.contains("timed out") && !slow.text.contains("never"),
        "{}",
        slow.text
    );
    std::thread::sleep(Duration::from_millis(300));
    let left = std::process::Command::new("pgrep")
        .args(["-f", "sleep 4243"])
        .output()
        .map_err(|e| e.to_string())?;
    assert!(left.stdout.is_empty(), "a descendant outlived the timeout");
    let pass = run.run(
        &call("echo 'gate unit: PASS'", serde_json::json!({})),
        &mut |_| {},
    );
    assert_eq!(pass.status, Status::Ok);
    assert_eq!(pass.receipt.record, None);
    assert!(pass.text.contains("not a gate result"), "{}", pass.text);
    Ok(())
}

#[test]
fn output_a_call_cut_is_retained_and_read_back_whole() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let mut run = tool("retain")?;
    run.retained = crate::tools::Retained::in_git_dir(&run.tree.join("g"), "s");
    // 100,000 numbered lines is far past what one result shows.
    let out = run.run(&call("seq 1 100000", serde_json::json!({})), &mut |_| {});
    assert!(
        out.text.contains("retained as result:1"),
        "{}",
        &out.text[out.text.len() - 300..]
    );
    assert!(
        out.text.contains("next: read result:1"),
        "{}",
        &out.text[out.text.len() - 300..]
    );
    let kept = run.retained.get(CallId(1)).ok_or("nothing retained")?;
    assert!(kept.starts_with(b"1\n2\n") && kept.ends_with(b"99999\n100000\n"));
    // Output that fits is shown whole and keeps nothing.
    let small = run.run(&call("echo hi", serde_json::json!({})), &mut |_| {});
    assert!(!small.text.contains("retained"), "{}", small.text);
    Ok(())
}

#[test]
fn a_stop_ends_the_command_and_every_descendant_and_reports_the_changes_as_unknown() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("cancel")?;
    let line = "echo x > src/part.rs; sleep 4244 & sleep 4244; echo never";
    let asked = call(line, serde_json::json!({"write": true, "timeout_s": 600}));
    // The supervisor's thread holds a handle and stops the call once the
    // command is really running.
    let (stops, part) = (Arc::clone(&run.stops), run.tree.join("src/part.rs"));
    let supervisor = std::thread::spawn(move || {
        let started = Instant::now();
        while !part.exists() && started.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(20));
        }
        stops.stop(CallId(1));
    });
    let stopped = run.run(&asked, &mut |_| {});
    supervisor
        .join()
        .map_err(|_| "the supervisor panicked".to_owned())?;
    assert_eq!(stopped.status, Status::Error);
    assert!(
        stopped.text.contains("stopped by the operator") && !stopped.text.contains("never"),
        "{}",
        stopped.text
    );
    assert!(
        stopped.text.contains("what it changed on disk is unknown"),
        "{}",
        stopped.text
    );
    std::thread::sleep(Duration::from_millis(300));
    let left = std::process::Command::new("pgrep")
        .args(["-f", "sleep 4244"])
        .output()
        .map_err(|e| e.to_string())?;
    assert!(left.stdout.is_empty(), "a descendant outlived the stop");
    Ok(())
}

#[test]
fn the_end_of_a_long_output_is_kept_and_the_rows_stream_while_it_runs() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("end")?;
    let line = "seq 1 20000; sleep 0.3; echo the-failure-is-here >&2; echo last-line";
    let mut shown = String::new();
    let long = run.run(&call(line, serde_json::json!({})), &mut |rows| {
        shown.push_str(rows);
    });
    assert!(long.text.starts_with("1\n2\n"), "{}", &long.text[..20]);
    assert!(
        long.text.contains("20000\n"),
        "the end of the stream is gone"
    );
    assert!(long.text.contains("last-line"), "{}", long.text);
    assert!(long.text.contains("bytes left out here"), "{}", long.text);
    assert!(long.text.contains("the-failure-is-here"), "{}", long.text);
    // Display only: what streamed is the output, not the record.
    assert!(shown.contains("last-line") && shown.contains("the-failure-is-here"));
    Ok(())
}

#[test]
fn malformed_arguments_are_refused_and_nothing_runs() -> TestResult {
    let run = tool("args")?;
    for bad in [
        r#"{"write": "yes"}"#,
        r#"{"timeout_s": "5"}"#,
        r#"{"net": true}"#,
    ] {
        let mut asked = call("echo ran > src/ran.rs", serde_json::json!({}));
        asked.args = bad.into();
        let refused = run.run(&asked, &mut |_| {});
        assert_eq!(refused.status, Status::Error, "{bad}");
        assert!(refused.text.starts_with("refused:"), "{}", refused.text);
        assert!(!run.tree.join("src/ran.rs").exists());
    }
    Ok(())
}

#[test]
fn a_change_made_between_two_commands_is_never_attributed_to_the_second() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("between")?;
    let first = run.run(&call("true", serde_json::json!({})), &mut |_| {});
    assert!(
        first.text.contains("changed nothing on disk"),
        "{}",
        first.text
    );
    // Someone else, not this session, changes the tree.
    std::fs::write(run.tree.join("src/outside.rs"), "x").map_err(|e| e.to_string())?;
    let second = run.run(&call("true", serde_json::json!({})), &mut |_| {});
    assert_eq!(second.status, Status::Ok, "{}", second.text);
    assert!(!second.text.contains("violation"), "{}", second.text);
    assert!(second.text.contains("cause is unknown"), "{}", second.text);
    assert!(
        !second.text.contains("changed nothing on disk"),
        "{}",
        second.text
    );
    Ok(())
}

#[test]
fn a_tool_root_is_found_on_the_path_read_only_with_its_credentials_masked() -> TestResult {
    if !contained() {
        return Ok(());
    }
    use std::os::unix::fs::PermissionsExt;
    let mut run = tool("roots")?;
    let root = std::env::temp_dir().join(format!("writfold-toolroot-{}", std::process::id()));
    std::fs::create_dir_all(root.join("bin")).map_err(|e| e.to_string())?;
    let hello = root.join("bin/hello-tool");
    std::fs::write(&hello, "#!/bin/sh\necho hello from $TOOL_HOME\n").map_err(|e| e.to_string())?;
    std::fs::set_permissions(&hello, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())?;
    std::fs::write(root.join("credentials.toml"), "secret-token\n").map_err(|e| e.to_string())?;
    let root = std::fs::canonicalize(root).map_err(|e| e.to_string())?;
    run.roots = crate::roots::Roots {
        bind: vec![root.clone()],
        masked: vec![root.join("credentials.toml")],
        path: vec![root.join("bin")],
        env: vec![("TOOL_HOME".into(), "tools".into())],
        ..Default::default()
    };
    let line = format!(
        "hello-tool; cat {r}/credentials.toml | wc -c; echo x > {r}/new 2>/dev/null; echo wrote=$?",
        r = root.display()
    );
    let out = run.run(&call(&line, serde_json::json!({})), &mut |_| {});
    assert!(
        out.text.starts_with("hello from tools\n0\nwrote=2\n"),
        "{}",
        out.text
    );
    assert!(!root.join("new").exists(), "a tool root was written");
    let bare = tool("noroots")?.run(&call("hello-tool", serde_json::json!({})), &mut |_| {});
    assert!(bare.text.contains("not found"), "{}", bare.text);
    Ok(())
}

#[test]
fn a_declared_list_nobody_accepted_says_so_in_the_result() -> TestResult {
    let mut run = tool("waiting")?;
    run.roots.waiting = Some("abc".into());
    let out = run.run(&call("true", serde_json::json!({})), &mut |_| {});
    if contained() {
        assert!(
            out.text.contains("has not accepted them") && out.text.contains("next:"),
            "{}",
            out.text
        );
    }
    Ok(())
}
