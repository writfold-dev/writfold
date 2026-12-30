//! `writfold sessions count` (#1419) over a scripted run of the real tools:
//! parallel calls and a child are all matched, each class of failure is what
//! its tool said, the tokens are those of `/usage`, and nothing a person or a
//! model wrote is printed.
use serde_json::{Value, json};
use std::path::Path;
use writfold_runtime::testdir::Dir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn call(tool: &str, kind: &str, subject: &str, args: Value) -> Value {
    let args = match args {
        Value::Null => String::new(),
        args => args.to_string(),
    };
    json!({"call": {"tool": tool, "kind": kind, "subject": subject, "args": args}})
}

fn edit(before: &str) -> Value {
    let args = json!({"path": "src/a.rs", "before": before, "after": "x"});
    call("edit", "write", "src/a.rs", args)
}

fn read(path: &str) -> Value {
    call("read", "read", path, Value::Null)
}

fn run(command: &str, args: Value) -> Value {
    call("run", "shell", command, args)
}

fn used(input: u64) -> Value {
    json!({"usage": {"input": input, "cached": input / 2, "output": 50, "after": 2}})
}

fn script() -> Value {
    let outside = json!({"outside": true, "why": "SECRETWHY"});
    json!({
        "prompt": "SECRETPROMPT",
        "turns": [
            [used(1000), edit("alpha"), read("src/a.rs"), read("src/SECRETNAME.rs")],
            [used(1100), edit("nothing-here"), edit("twice")],
            [used(1200), read("src/a.rs")],
            [used(1300), read("src/a.rs")],
            [used(1400), run("exit 3", json!({})), run("sleep 5", json!({"timeout_s": 1}))],
            [used(1500), run("git push", json!({})), run("echo SECRETCMD", outside)],
            [used(1600), call("spawn", "spawn", "look", json!({"task": "look"})),
             call("SECRETTOOL", "read", "x", Value::Null)],
            [used(1700), "done"],
        ],
        "children": {"1": [
            [used(500), read("src/a.rs"), read("src/a.rs")],
            [used(600), {"text": "SECRETANSWER"}, "done"],
        ]},
    })
}

fn agent(kb: &Path, args: &[&str]) -> TestResult<String> {
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("HOME", kb.with_file_name("home"))
        .env_remove("XDG_CONFIG_HOME")
        .env("TMPDIR", kb.with_file_name("tmp"))
        .env("OPENAI_API_KEY", "not-a-key")
        .current_dir(kb)
        .args(args)
        .output()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{args:?}: {text}{said}");
    Ok(text)
}

fn journal(kb: &Path) -> TestResult<Vec<u8>> {
    let path = kb.join(".git/writfold/journal/session-s-count.jsonl");
    Ok(std::fs::read(path)?)
}

/// Which build wrote the journal is printed, and that a journal from before
/// does not say (#1587).
fn says_who_wrote_it(dir: &Dir, kb: &Path, rows: &str, journal: &[u8]) -> TestResult {
    let version = env!("CARGO_PKG_VERSION");
    let written = format!("written by: {version}");
    assert!(rows.contains(&written), "{rows}");
    let stamped = format!("{{\"version\":\"{version}\"}}");
    let old = std::str::from_utf8(journal)?.replace(&stamped, "true");
    let file = dir.join("old.jsonl");
    std::fs::write(&file, old)?;
    let of_old = agent(kb, &["sessions", "count", &file.display().to_string()])?;
    let unsaid = "written by: version not recorded";
    assert!(of_old.contains(unsaid), "{of_old}");
    Ok(())
}

/// Each call the model was answered for has a line with what it was told: a
/// `returned` line, or a `given` one (#1587).
fn every_release_has_its_words(journal: &[u8]) -> TestResult {
    let lines: Vec<Value> = (std::str::from_utf8(journal)?.lines())
        .map(serde_json::from_str)
        .collect::<Result<_, _>>()?;
    let calls = |of: fn(&Value) -> &Value| -> Vec<u64> {
        lines.iter().filter_map(|line| of(line).as_u64()).collect()
    };
    let released = calls(|line| &line["released"]["call"]);
    let mut told = calls(|line| &line["applied"]["returned"]["call"]);
    told.extend(calls(|line| &line["given"]["call"]));
    assert!(!released.is_empty());
    for call in released {
        assert!(told.contains(&call), "call {call}: {lines:#?}");
    }
    assert!(
        lines
            .iter()
            .any(|line| line["given"]["refused"].is_string())
    );
    Ok(())
}

/// The failures of `run`, its commands that ended non-zero, and the requests
/// of which every call failed. Without a sandbox, as in the unit gate's
/// container, `run` starts no command: request 5, `exit 3` and the one that
/// is timed out, fails too.
fn of_commands() -> (Value, u64, u64) {
    match writfold_runtime::contain::available() {
        true => (json!({"refused by the harness": 2, "timeout": 1}), 1, 2),
        false => (
            json!({"refused by the harness": 2, "sandbox denied": 2}),
            0,
            3,
        ),
    }
}

#[test]
fn a_scripted_run_is_counted_as_its_tools_said_it_and_nothing_written_is_printed() -> TestResult {
    let dir = Dir::new("agent-count")?;
    for folder in ["kb/inventory/assets", "kb/src", "home", "tmp"] {
        std::fs::create_dir_all(dir.join(folder))?;
    }
    let kb = std::fs::canonicalize(dir.join("kb"))?;
    std::fs::write(kb.join("src/a.rs"), "alpha\ntwice\ntwice\n")?;
    let git = writfold_runtime::testdir::command("git")
        .arg("-C")
        .arg(&kb)
        .args(["init", "-q"])
        .status()?;
    assert!(git.success());
    let file = dir.join("script.json");
    std::fs::write(&file, script().to_string())?;
    let file = file.display().to_string();
    let flags = ["--kb", ".", "--session", "s-count", "--script", &file];
    agent(&kb, &flags)?;
    let before = journal(&kb)?;

    every_release_has_its_words(&before)?;
    let count = ["sessions", "count", "--kb", "."];
    let rows = agent(&kb, &count)?;
    says_who_wrote_it(&dir, &kb, &rows, &before)?;
    let told = agent(&kb, &[count.as_slice(), &["--json"]].concat())?;
    let counted: Value = serde_json::from_str(&told)?;
    assert_eq!(rows, agent(&kb, &count)?, "two counts differ");
    assert_eq!(before, journal(&kb)?, "a count wrote to the journal");
    for secret in ["SECRET", "src/", "git push", "echo", "s-count"] {
        assert!(
            !rows.contains(secret) && !told.contains(secret),
            "{secret}: {rows}"
        );
    }

    // Every call is matched: the parallel ones and the child's.
    let none = json!({"journals": 0, "calls_without_an_end": 0, "released_without_a_call": 0});
    assert_eq!(counted["not_counted"], none, "{told}");
    let tools = &counted["tools"];
    let calls = |tool: &str| tools[tool]["calls"].as_u64();
    let all = ["edit", "read", "run", "spawn", "other"].map(calls);
    assert_eq!(all, [3, 6, 4, 1, 1].map(Some), "{told}");
    // #1584: edit("alpha") with no prior view applies directly; only the
    // absent and ambiguous edits fail.
    let edits = json!({"edit: more than one match": 1, "edit: no match": 1});
    assert_eq!(tools["edit"]["failures"], edits, "{told}");
    assert_eq!(tools["read"]["failures"], json!({"not there": 1}), "{told}");
    let (runs, non_zero, all_failed) = of_commands();
    assert_eq!(tools["run"]["failures"], runs, "{told}");
    let ended = tools["run"]["ended_non_zero"].as_u64();
    assert_eq!(ended.unwrap_or_default(), non_zero, "{told}");
    // Requests 2 (both edits) and 6 (both refused) had every call fail; the
    // read after the failed edits is not one with nothing in between.
    let wasted = &counted["wasted"];
    assert_eq!(wasted["every_call_failed"], all_failed, "{told}");
    assert_eq!(wasted["requests_with_calls"], 8, "{told}");
    assert_eq!(wasted["read_again"], 2, "{told}");
    assert_eq!(counted["turns"], 1);
    assert_eq!(counted["turn_ends"]["answered"], 1);
    assert_eq!(counted["turn_ends"]["out_of_requests"], 0);

    // The tokens are those of `/usage`.
    let flags = ["--kb", ".", "--prompt", "/usage", "--session", "s-count"];
    let usage = agent(&kb, &flags)?;
    let row = |name: &str| -> Vec<String> {
        let line = (usage.lines()).find(|line| line.trim_start().starts_with(name));
        line.unwrap_or_default()
            .split_whitespace()
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(
        row("reported"),
        ["reported", "10", "11.9k", "5.9k", "(50%)", "500"],
        "{usage}"
    );
    let total = &counted["total"];
    assert_eq!(
        (
            &total["requests"],
            &total["tokens_in"],
            &total["tokens_out"]
        ),
        (&json!(10), &json!(11_900), &json!(500)),
    );
    assert_eq!(total["cached_per_mille"], 500);
    Ok(())
}

/// A turn that spends its whole allowance ends out of requests (#1581): in
/// its last words, in the count, and never as answered.
#[test]
fn a_turn_out_of_requests_is_counted_so_and_not_as_answered() -> TestResult {
    let dir = Dir::new("agent-count-allowance")?;
    for folder in ["kb/inventory/assets", "home/.config/writfold", "tmp"] {
        std::fs::create_dir_all(dir.join(folder))?;
    }
    std::fs::write(
        dir.join("home/.config/writfold/harness.toml"),
        "schema = \"writfold-harness/1\"\n[turn]\nrequests = 20\n",
    )?;
    let kb = std::fs::canonicalize(dir.join("kb"))?;
    std::fs::write(kb.join("a.txt"), "alpha\n")?;
    let git = writfold_runtime::testdir::command("git")
        .arg("-C")
        .arg(&kb)
        .args(["init", "-q"])
        .status()?;
    assert!(git.success());
    let turns: Vec<Value> = (0..25).map(|_| json!([read("a.txt")])).collect();
    let file = dir.join("script.json");
    let script = json!({"prompt": "go", "turns": turns});
    std::fs::write(&file, script.to_string())?;
    let file = file.display().to_string();
    let flags = ["--kb", ".", "--session", "s-count", "--script", &file];
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("HOME", dir.join("home"))
        .env_remove("XDG_CONFIG_HOME")
        .env("TMPDIR", dir.join("tmp"))
        .current_dir(&kb)
        .args(flags)
        .output()?;
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.contains("status: ended: out of requests (20) · a prompt goes on"),
        "{said}"
    );
    assert!(said.contains("6 model requests left") || said.contains("4 model requests left"));
    let written = String::from_utf8(journal(&kb)?)?;
    assert_eq!(written.matches("\"out_of_requests\":20").count(), 1);
    let count = ["sessions", "count", "--kb", ".", "--json"];
    let counted: Value = serde_json::from_str(&agent(&kb, &count)?)?;
    assert_eq!(counted["turn_ends"]["out_of_requests"], 1, "{counted}");
    assert_eq!(counted["turn_ends"]["answered"], 0, "{counted}");
    // A journal with no line, as before v0.6.0-dev.91.7: it asked for one
    // request more than it had, which the replay says by itself.
    let old: String = written
        .lines()
        .filter(|row| !row.contains("\"out_of_requests\":20"))
        .map(|row| format!("{row}\n"))
        .collect();
    let file = dir.join("old.jsonl");
    std::fs::write(&file, old)?;
    let of_old = ["sessions", "count", &file.display().to_string()];
    let rows = agent(&kb, &of_old)?;
    assert!(rows.contains("out of requests 1"), "{rows}");
    // One this build cannot read (a newer must_understand contract line): named
    // first, with why, and exit 1.
    let damaged = format!(
        "{written}{{\"future_gate\":{{\"v\":2}},\"must_understand\":true,\"requires_contract\":99,\"seq\":9999}}\n"
    );
    let file = dir.join("newer.jsonl");
    std::fs::write(&file, damaged)?;
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("HOME", dir.join("home"))
        .current_dir(&kb)
        .args(["sessions", "count", &file.display().to_string()])
        .output()?;
    let rows = String::from_utf8_lossy(&out.stdout);
    let first = rows.lines().next().unwrap_or_default();
    assert!(
        first.starts_with("not read: newer.jsonl: line ") && first.contains("written by:"),
        "{rows}"
    );
    assert!(rows.contains("totals of 0 of 1 journals"), "{rows}");
    assert_eq!(out.status.code(), Some(1), "{rows}");
    // Resumed, the journaled number and line replay.
    let flags = ["--kb", ".", "--prompt", "/usage", "--session", "s-count"];
    agent(&kb, &flags)?;
    Ok(())
}

/// A turn answered with its last request is answered. In a journal from
/// before v0.6.0-dev.91.7, whose sittings name no number and had 100, it is
/// not said whether it was cut, and the count says that.
#[test]
fn an_answer_on_the_last_request_is_answered_but_in_an_old_journal() -> TestResult {
    let dir = Dir::new("agent-count-last")?;
    for folder in ["kb/inventory/assets", "home", "tmp"] {
        std::fs::create_dir_all(dir.join(folder))?;
    }
    let kb = std::fs::canonicalize(dir.join("kb"))?;
    std::fs::write(kb.join("a.txt"), "alpha\n")?;
    let git = writfold_runtime::testdir::command("git")
        .arg("-C")
        .arg(&kb)
        .args(["init", "-q"])
        .status()?;
    assert!(git.success());
    let mut turns: Vec<Value> = (0..99).map(|_| json!([read("a.txt")])).collect();
    turns.push(json!(["done"]));
    let file = dir.join("script.json");
    std::fs::write(&file, json!({"prompt": "go", "turns": turns}).to_string())?;
    let file = file.display().to_string();
    writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("HOME", dir.join("home"))
        .env("TMPDIR", dir.join("tmp"))
        .current_dir(&kb)
        .args(["--kb", ".", "--session", "s-count", "--script", &file])
        .output()?;
    let written = String::from_utf8(journal(&kb)?)?;
    let count = ["sessions", "count", "--kb", ".", "--json"];
    let counted: Value = serde_json::from_str(&agent(&kb, &count)?)?;
    assert_eq!(counted["turn_ends"]["answered"], 1, "{counted}");
    assert!(written.contains(",\"requests\":300"), "{written}");
    let old = written.replace(",\"requests\":300", "");
    // Its sittings had 100 requests, and the answer took the last one.
    let file = dir.join("old.jsonl");
    std::fs::write(&file, old)?;
    let rows = agent(&kb, &["sessions", "count", &file.display().to_string()])?;
    assert!(rows.contains("answered, at the allowance 1"), "{rows}");
    Ok(())
}
