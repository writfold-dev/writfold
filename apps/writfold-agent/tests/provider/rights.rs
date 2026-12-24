//! A call runs with its own agent's rights (#1202).
use super::*;

/// One scripted call.
fn call(tool: &str, kind: &str, subject: &str, args: serde_json::Value) -> serde_json::Value {
    serde_json::json!([{"call": {"tool": tool, "kind": kind, "subject": subject,
        "args": args.to_string()}}])
}

/// A child, as `spawn` names one without `tree`: in the shared tree and
/// without write.
fn spawns(name: &str) -> serde_json::Value {
    call(
        "spawn",
        "spawn",
        name,
        serde_json::json!({"task": "Do it."}),
    )
}

fn writes(file: &str) -> serde_json::Value {
    call(
        "run",
        "shell",
        &format!("echo x > {file}"),
        serde_json::json!({"write": true, "why": "to write it"}),
    )
}

/// Run `script` with every grant the operator's own sitting has, and give
/// back what was printed.
fn scripted(
    kb: &Path,
    run: &str,
    home: Option<&Path>,
    script: &serde_json::Value,
) -> TestResult<String> {
    let file = kb.with_file_name("script.json");
    put(&file, &script.to_string())?;
    let mut command = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"));
    command
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(kb)
        .arg("--kb")
        .arg(kb)
        .args(["--run", run, "--script"])
        .arg(&file)
        .env_remove("XDG_CONFIG_HOME")
        .env("XDG_STATE_HOME", kb.with_file_name("state"));
    if let Some(home) = home {
        command.env("HOME", home);
    } else {
        command.env("XDG_CONFIG_HOME", "/nonexistent/writfold-test-config");
    }
    let out = command.output()?;
    Ok(format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    ))
}

#[test]
fn a_child_without_write_does_not_write_with_run() -> TestResult {
    let (_dir, kb, run) = world("child-write")?;
    let file = "src/by-child.txt";
    let by = |spawn: serde_json::Value| {
        serde_json::json!({"prompt": "go", "turns": [spawn, ["done"]],
            "children": {"1": [writes(file), ["done"]]}})
    };
    let text = scripted(&kb, &run, None, &by(spawns("reader")))?;
    assert!(!kb.join(file).exists(), "{text}");
    // The same child with write does write: its command reaches the tool.
    let writer = serde_json::json!({"task": "Do it.", "write": true});
    let writer = call("spawn", "spawn", "writer", writer);
    let text = scripted(&kb, &run, None, &by(writer))?;
    assert!(kb.join(file).exists(), "{text}");
    Ok(())
}

#[test]
fn a_grandchild_without_write_does_not_write_with_run() -> TestResult {
    let (_dir, kb, run) = world("grandchild-write")?;
    let file = "src/by-grandchild.txt";
    let script = serde_json::json!({"prompt": "go",
        "turns": [spawns("reader"), ["done"]],
        "children": {"1": [spawns("deeper"), ["done"]], "2": [writes(file), ["done"]]}});
    let text = scripted(&kb, &run, None, &script)?;
    assert!(!kb.join(file).exists(), "{text}");
    Ok(())
}

/// A standing holds the network for the session; a child whose profile does
/// not ask for it still has none.
#[test]
fn a_child_without_the_network_grant_does_not_reach_it_with_run() -> TestResult {
    let (dir, kb, run) = world("child-network")?;
    put(
        &kb.join(".writfold/agents/scout.toml"),
        "schema = \"writfold-agent-profile/2\"\nid = \"scout\"\ndescription = \"Looks.\"\nskills = []\ntools = [\"read\", \"run\"]\ninstructions = \"You look.\"\n",
    )?;
    for tool in ["read", "run"] {
        put(
            &kb.join(format!(".writfold/tools/{tool}.toml")),
            &format!("schema = \"writfold-tool/1\"\nid = \"{tool}\"\ndescription = \"A tool.\"\n"),
        )?;
    }
    put(
        &kb.join(".writfold/plans/look.toml"),
        "schema = \"writfold-plan/1\"\nname = \"look\"\nsteps = [\n  \"review: deliver:pr-comment\",\n]\n",
    )?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "a profile"])?;
    let used: Vec<String> = ["plan", "use", "look", "--run", &run]
        .map(str::to_owned)
        .into();
    let out = writfold_app::kb::main(&used, kb.clone());
    assert!(out.stderr.is_empty(), "{}{}", out.stdout, out.stderr);
    put(
        &dir.join("home/.config/writfold/harness.toml"),
        "schema = \"writfold-harness/1\"\n[effects]\nnetwork = \"held\"\n",
    )?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let reach = call(
        "run",
        "shell",
        &format!(
            "python3 -c 'import socket; socket.create_connection((\"127.0.0.1\", {port}), 5)'"
        ),
        serde_json::json!({"network": true, "why": "to reach it"}),
    );
    let by = |name: &str, args: serde_json::Value| {
        serde_json::json!({"prompt": "go",
            "turns": [call("spawn", "spawn", name, args), ["done"]],
            "children": {"1": [reach.clone(), ["done"]]}})
    };
    let home = dir.join("home");
    let scout = by(
        "scout",
        serde_json::json!({"declared": true, "task": "Look."}),
    );
    let text = scripted(&kb, &run, Some(&home), &scout)?;
    assert!(listener.accept().is_err(), "the child reached out: {text}");
    // A plain child holds the network, and the same command reaches it.
    let plain = by("reader", serde_json::json!({"task": "Look."}));
    let text = scripted(&kb, &run, Some(&home), &plain)?;
    assert!(listener.accept().is_ok(), "not reached: {text}");
    Ok(())
}
