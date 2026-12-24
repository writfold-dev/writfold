//! Tool roots (#548) and a stop from the terminal's thread (#529).
use super::*;
use writfold_runtime::testdir::Dir;

#[test]
fn a_tool_root_is_found_on_the_path_read_only_with_its_credentials_masked() -> TestResult {
    if !contained() {
        return Ok(());
    }
    use std::os::unix::fs::PermissionsExt;
    let mut run = tool("roots")?;
    let guard = Dir::new("toolroot").map_err(|e| e.to_string())?;
    let root = guard.join("root");
    std::fs::create_dir_all(root.join("bin")).map_err(|e| e.to_string())?;
    let hello = root.join("bin/hello-tool");
    std::fs::write(&hello, "#!/bin/sh\necho hello from $TOOL_HOME\n").map_err(|e| e.to_string())?;
    std::fs::set_permissions(&hello, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())?;
    std::fs::write(root.join("credentials.toml"), "secret-token\n").map_err(|e| e.to_string())?;
    let root = std::fs::canonicalize(root).map_err(|e| e.to_string())?;
    run.roots = crate::roots::Shared::from(crate::roots::Roots {
        bind: vec![root.clone()],
        masked: vec![root.join("credentials.toml")],
        path: vec![root.join("bin")],
        env: vec![("TOOL_HOME".into(), "tools".into())],
        ..Default::default()
    });
    let line = format!(
        "hello-tool; cat {r}/credentials.toml | wc -c; echo x > {r}/new 2>/dev/null; echo wrote=$?",
        r = root.display()
    );
    let out = run.run_given(&call(&line, serde_json::json!({})), &mut |_| {});
    assert!(
        out.text.starts_with("hello from tools\n0\nwrote=2\n"),
        "{}",
        out.text
    );
    assert!(!root.join("new").exists(), "a tool root was written");
    let bare = tool("noroots")?.run_given(&call("hello-tool", serde_json::json!({})), &mut |_| {});
    let dirs = "/usr/local/bin, /usr/bin, /bin";
    assert_eq!(
        bare.text,
        format!(
            "error: no program named hello-tool is on the sandbox's path ({dirs}) or on the operator's\nnext: use another program, or tell the operator to install hello-tool\n"
        )
    );
    Ok(())
}

/// #907: the model read `bwrap: execvp cargo` as a reason to ask for
/// `outside`. It is told where the program is and what would show it.
#[test]
fn a_program_the_sandbox_does_not_show_names_the_tool_roots() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("hidden")?;
    let line = run.run_given(
        &call("no-such-tool | cat; no-such-tool", serde_json::json!({})),
        &mut |_| {},
    );
    assert!(line.text.contains("exit 127\n"), "{}", line.text);
    assert!(
        line.text.contains("next: tell the operator which folder"),
        "{}",
        line.text
    );
    // The build's own cargo is under the home folder on most machines.
    let own = std::env::var_os("PATH").unwrap_or_default();
    let own: Vec<_> = std::env::split_paths(&own).collect();
    let roots = crate::roots::Roots::default();
    if sandbox::find("cargo", &sandbox::dirs(&roots)).is_none()
        && let Some(file) = sandbox::find("cargo", &own)
    {
        let out = run.run_given(&call("cargo --version", serde_json::json!({})), &mut |_| {});
        let at = format!(
            "it is at {}, which the sandbox does not show",
            file.display()
        );
        assert!(
            out.text.starts_with("error: cargo is not on"),
            "{}",
            out.text
        );
        assert!(out.text.contains(&at), "{}", out.text);
        assert!(out.text.contains("`[run] tools`"), "{}", out.text);
    }
    Ok(())
}

#[test]
fn a_declared_list_nobody_accepted_says_so_in_the_result() -> TestResult {
    let mut run = tool("waiting")?;
    run.roots = crate::roots::Shared::from(crate::roots::Roots {
        waiting: Some("abc".into()),
        ..run.roots.now()
    });
    let out = run.run_given(&call("true", serde_json::json!({})), &mut |_| {});
    if contained() {
        assert!(
            out.text.contains("has not accepted them") && out.text.contains("next:"),
            "{}",
            out.text
        );
    }
    Ok(())
}

#[test]
fn stopping_an_agent_from_another_thread_ends_only_its_commands_and_their_descendants() -> TestResult
{
    if !contained() {
        return Ok(());
    }
    let run = tool("agent-stop")?;
    let mut asked = call(
        "echo x > src/part.rs; sleep 4245 & sleep 4245; echo never",
        serde_json::json!({"write": true, "timeout_s": 600}),
    );
    asked.agent = AgentId(2);
    let (stops, part) = (Arc::clone(&run.stops), run.tree.join("src/part.rs"));
    let supervisor = std::thread::spawn(move || {
        let started = Instant::now();
        while !part.exists() && started.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(20));
        }
        // A sibling's stop reaches nothing; the owner's reaches the command.
        stops.stop_agents(&[AgentId(3)]);
        std::thread::sleep(Duration::from_millis(300));
        stops.stop_agents(&[AgentId::MAIN, AgentId(2)]);
    });
    let began = Instant::now();
    let stopped = run.run_given(&asked, &mut |_| {});
    supervisor.join().map_err(|why| {
        format!(
            "the supervisor panicked: {}",
            crate::live::panic_text(&*why)
        )
    })?;
    assert!(
        began.elapsed() < Duration::from_secs(30),
        "the command was not stopped"
    );
    assert_eq!(stopped.status, Status::Error);
    assert!(
        stopped.text.contains("stopped by the operator") && !stopped.text.contains("never"),
        "{}",
        stopped.text
    );
    let told = "changes unknown: the command was stopped before it finished\nnext: ";
    assert!(stopped.text.contains(told), "{}", stopped.text);
    std::thread::sleep(Duration::from_millis(300));
    let left = std::process::Command::new("pgrep")
        .args(["-f", "sleep 4245"])
        .output()
        .map_err(|e| e.to_string())?;
    assert!(left.stdout.is_empty(), "a descendant outlived the stop");
    Ok(())
}

/// From the stop key to the command and every descendant gone (#532): the
/// budget is p95 100 ms. The check binds in a release build; a debug build
/// prints the numbers and holds only that nothing outlives the stop.
#[test]
fn the_stop_key_ends_a_command_and_its_descendants_within_the_budget() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("stop-latency")?;
    let mut took: Vec<Duration> = Vec::new();
    for round in 0..20u32 {
        let marker = 4_300 + round;
        let line = format!("echo x > src/part.rs; sleep {marker} & sleep {marker}; echo never");
        let asked = call(&line, serde_json::json!({"write": true, "timeout_s": 600}));
        let (stops, part) = (Arc::clone(&run.stops), run.tree.join("src/part.rs"));
        // The last round's file must not tell this round's supervisor the
        // command is already running: a stop before the call starts is lost.
        let _ = std::fs::remove_file(&part);
        let supervisor = std::thread::spawn(move || {
            let waiting = Instant::now();
            while !part.exists() && waiting.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(5));
            }
            std::thread::sleep(Duration::from_millis(30));
            let key = Instant::now();
            stops.stop(CallId(1));
            key
        });
        let stopped = run.run_given(&asked, &mut |_| {});
        let done = Instant::now();
        let key = supervisor.join().map_err(|why| {
            format!(
                "the supervisor panicked: {}",
                crate::live::panic_text(&*why)
            )
        })?;
        assert_eq!(stopped.status, Status::Error, "{}", stopped.text);
        took.push(done.duration_since(key));
        let left = std::process::Command::new("pgrep")
            .args(["-f", &format!("sleep {marker}")])
            .output()
            .map_err(|e| e.to_string())?;
        assert!(left.stdout.is_empty(), "a descendant outlived the stop");
    }
    took.sort();
    let p95 = took[took.len() * 95 / 100];
    eprintln!(
        "stop key to command returned: p50 {:?} p95 {p95:?}",
        took[took.len() / 2]
    );
    if !cfg!(debug_assertions) {
        assert!(p95 <= Duration::from_millis(100), "p95 {p95:?} over 100 ms");
    }
    Ok(())
}

/// #907: a folder that is not there is a mistake in the call, not a refusal,
/// and says what to do.
#[test]
fn a_named_folder_that_does_not_exist_says_what_to_name() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("nofolder")?;
    let asked = call(
        "true",
        serde_json::json!({"read": ["/nonexistent-writfold"], "why": "to look"}),
    );
    run.approve(&asked);
    let out = run.run_given(&asked, &mut |_| {});
    assert_eq!(
        out.text,
        "error: /nonexistent-writfold: No such file or directory (os error 2)\nnext: name a folder that exists, such as its parent, or create it inside the work tree"
    );
    Ok(())
}

/// A folder that holds the home folder would show it.
#[test]
fn home_and_what_holds_it_are_no_folders_to_bind() -> std::io::Result<()> {
    let scratch = writfold_runtime::testdir::Dir::new("h")?;
    let up = std::fs::canonicalize(&scratch)?;
    let home = up.join("u");
    std::fs::create_dir_all(home.join("src"))?;
    let named = |path: &std::path::Path| sandbox::resolve(&path.display().to_string(), Some(&home));
    assert!(named(&home).is_err() && named(&up).is_err());
    assert!(named(&home.join("src")).is_ok());
    Ok(())
}

/// A browser that cannot start its own sandbox is told the way (#1317).
#[test]
fn a_browser_without_its_sandbox_is_told_the_way() {
    let failed = "FATAL:zygote_host_impl_linux.cc(145)] No usable sandbox! If you are";
    assert!(barred::browser(failed).contains("--no-sandbox"));
    assert_eq!(barred::browser("error: no such file"), "");
}
