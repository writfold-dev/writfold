//! What a child without a right does not do through `run`, over the real
//! adapter and engine.
use super::*;

/// A stream in which the model asks for `calls`.
fn asks(calls: &[(&str, serde_json::Value)]) -> &'static str {
    use serde_json::json;
    let mut events = vec![json!({"type": "response.created",
        "response": {"id": "resp_c", "status": "in_progress"}})];
    for (at, (name, arguments)) in calls.iter().enumerate() {
        let arguments = arguments.to_string();
        let item = json!({"type": "function_call", "id": format!("fc_{at}"),
            "call_id": format!("call_{at}"), "name": name, "arguments": arguments});
        events.push(
            json!({"type": "response.output_item.added", "output_index": at,
            "item": {"type": "function_call", "id": format!("fc_{at}"),
                "call_id": format!("call_{at}"), "name": name, "arguments": ""}}),
        );
        events.push(json!({"type": "response.function_call_arguments.done",
            "item_id": format!("fc_{at}"), "output_index": at, "arguments": arguments}));
        events.push(
            json!({"type": "response.output_item.done", "output_index": at,
            "item": item}),
        );
    }
    events.push(
        json!({"type": "response.completed", "response": {"id": "resp_c",
        "status": "completed",
        "usage": {"input_tokens": 20, "output_tokens": 4, "total_tokens": 24}}}),
    );
    let text: String = events
        .iter()
        .map(|data| {
            let kind = data["type"].as_str().unwrap_or_default();
            format!("event: {kind}\ndata: {data}\n\n")
        })
        .collect();
    text.leak()
}

/// A child of the agent that asks, as `spawn` names one without `tree`: in
/// the shared tree and without write.
fn spawns(name: &str) -> &'static str {
    asks(&[(
        "spawn",
        serde_json::json!({"name": name, "prompt": "Do it."}),
    )])
}

fn writes(file: &str) -> &'static str {
    asks(&[(
        "run",
        serde_json::json!({"command": format!("echo x > {file}"), "write": true,
            "why": "to write it"}),
    )])
}

/// Run one prompt over `streams` and give back every request sent.
fn over(kb: &Path, run: &str, streams: Vec<&'static str>) -> TestResult<(String, String)> {
    let (base, seen) = serve(streams)?;
    let (text, _) = agent(kb, run, &base, Some(KEY))?;
    let sent = seen.lock().map(|l| l.join("\n")).unwrap_or_default();
    Ok((text, sent))
}

/// What the run tool says to an agent that asks to write and may not.
const NO_WRITE: &str = "holds no write grant";

#[test]
fn a_child_without_write_does_not_write_with_run() -> TestResult {
    let (_dir, kb, run) = world("child-write")?;
    let file = "src/by-child.txt";
    let (text, sent) = over(&kb, &run, vec![spawns("reader"), writes(file), TEXT, TEXT])?;
    assert!(!kb.join(file).exists(), "{text}");
    assert!(sent.contains(NO_WRITE), "{text}\n{sent}");
    // The same command does write for the agent that holds write. Without a
    // sandbox, as in the unit gate's container, `run` refuses every command.
    if !writfold_runtime::contain::available() {
        eprintln!("no containment here: the write by the agent that holds write is skipped");
        return Ok(());
    }
    let (text, _) = over(&kb, &run, vec![writes(file), TEXT])?;
    assert!(kb.join(file).exists(), "{text}");
    Ok(())
}

#[test]
fn a_grandchild_without_write_does_not_write_with_run() -> TestResult {
    let (_dir, kb, run) = world("grandchild-write")?;
    let file = "src/by-grandchild.txt";
    let streams = vec![
        spawns("reader"),
        spawns("deeper"),
        writes(file),
        TEXT,
        TEXT,
        TEXT,
    ];
    let (text, sent) = over(&kb, &run, streams)?;
    assert!(!kb.join(file).exists(), "{text}");
    assert!(sent.contains(NO_WRITE), "{text}\n{sent}");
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
        "schema = \"writfold-harness/1\"\n[hold]\nscopes = [\"network\"]\n",
    )?;
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let reach = asks(&[(
        "run",
        serde_json::json!({"command":
            format!("python3 -c 'import socket; socket.create_connection((\"127.0.0.1\", {port}), 5)'"),
            "network": true, "why": "to reach it"}),
    )]);
    let spawn = asks(&[(
        "spawn",
        serde_json::json!({"profile": "scout", "prompt": "Look."}),
    )]);
    let (base, seen) = serve(vec![spawn, reach, TEXT, TEXT])?;
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(&kb)
        .arg("--kb")
        .arg(&kb)
        .args(["--run", &run, "--prompt", "Look."])
        .env("HOME", dir.join("home"))
        .env_remove("XDG_CONFIG_HOME")
        .env("XDG_STATE_HOME", kb.with_file_name("state"))
        .env("OPENAI_API_KEY", KEY)
        .env("OPENAI_BASE_URL", &base)
        .output()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let sent = seen.lock().map(|l| l.join("\n")).unwrap_or_default();
    assert!(
        listener.accept().is_err(),
        "the child reached out: {text}\n{sent}"
    );
    assert!(sent.contains("holds no network grant"), "{text}\n{sent}");
    Ok(())
}
