//! A delivery through the harness (#469): the model names a candidate and
//! a route; the host checks the candidate at the `deliver` and `publish`
//! sites and sends its exact bytes itself, then records the post. A post
//! typed into `run` is judged by the delivery guard, and a candidate that
//! is already posted is refused.
use std::path::{Path, PathBuf};
use writfold_runtime::testdir::Dir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const MODE: &str = "schema = \"writfold-delivery-mode/1\"\nmode = \"slack-summary\"\nchecks = [\"paragraphs.bounded\"]\nparagraph_words = 40\n";
const TEXT: &str = "Shipped the fix.\n\nTests pass.\n";

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

fn git(dir: &Path, args: &[&str]) -> TestResult {
    let status = writfold_runtime::testdir::command("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=t@example.invalid", "-c", "user.name=t"])
        .args(args)
        .status()?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("git {args:?} failed").into())
}

fn kb_verb(kb: &Path, words: &[&str]) -> String {
    let args: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
    let out = writfold_app::kb::main(&args, kb.to_path_buf());
    out.stdout + &out.stderr
}

/// A KB that is also the work tree, with a mode, a route that writes the
/// body it is given to `sent.txt`, a run and one candidate.
fn world(name: &str) -> TestResult<(Dir, PathBuf, String, String)> {
    world_with(name, "sh post.sh: mode=slack-summary body=--text")
}

fn world_with(name: &str, route: &str) -> TestResult<(Dir, PathBuf, String, String)> {
    let dir = Dir::new(&format!("publish-{name}"))?;
    std::fs::create_dir_all(dir.join("tmp"))?;
    let kb = dir.join("kb");
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    put(&kb.join("README.md"), "demo\n")?;
    git(&kb, &["init", "-q"])?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "fixture"])?;
    let kb = std::fs::canonicalize(&kb)?;
    let out = kb_verb(
        &kb,
        &[
            "checkpoint",
            "--new-run",
            "--project",
            "demo",
            "--task",
            "post",
            "--note",
            "start",
        ],
    );
    let run = out
        .split_whitespace()
        .nth(1)
        .filter(|id| id.starts_with("run-"))
        .ok_or(format!("no run: {out}"))?
        .to_owned();
    let post = kb.join("post.sh");
    put(&post, "#!/bin/sh\nprintf '%s' \"$2\" > sent.txt\n")?;
    writfold_runtime::testdir::command("chmod")
        .arg("+x")
        .arg(&post)
        .status()?;
    put(&kb.join(".writfold/deliveries/slack-summary.toml"), MODE)?;
    put(
        &kb.join(".writfold/deliveries/guard.toml"),
        &format!("schema = \"writfold-guard/1\"\nroutes = [\"{route}\"]\n"),
    )?;
    put(&kb.join("draft.md"), TEXT)?;
    let said = kb_verb(
        &kb,
        &[
            "deliver",
            "prepare",
            "--mode",
            "slack-summary",
            "--from",
            "draft.md",
            "--audience",
            "internal",
            "--destination",
            "#team",
            "--run",
            &run,
        ],
    );
    let id = said
        .split_whitespace()
        .find(|w| w.len() == 13 && w.contains('Z') && w.contains('-'))
        .or_else(|| said.split_whitespace().find(|w| w.starts_with("2026")))
        .ok_or(format!("no candidate: {said}"))?
        .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .to_owned();
    Ok((dir, kb, run, id))
}

fn agent(kb: &Path, run: &str, session: &str, script: &str) -> TestResult<(String, i32)> {
    agent_with(kb, run, session, script, "")
}

fn agent_with(
    kb: &Path,
    run: &str,
    session: &str,
    script: &str,
    extra: &str,
) -> TestResult<(String, i32)> {
    let file = kb.with_file_name(format!(
        "{}.script.json",
        kb.file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default()
    ));
    put(&file, script)?;
    // A script has no operator to ask, so the operator's own harness file
    // holds delivery and publishing (#550): a repository could not.
    let home = kb.with_file_name(format!(
        "{}.home",
        kb.file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default()
    ));
    put(
        &home.join(".config/writfold/harness.toml"),
        &format!(
            "schema = \"writfold-harness/1\"\n[hold]\nscopes = [\"deliver\", \"publish\"]\n{extra}"
        ),
    )?;
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("HOME", &home)
        .env_remove("XDG_CONFIG_HOME")
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(kb)
        .arg("--kb")
        .arg(kb)
        .args(["--run", run, "--session", session, "--script"])
        .arg(file)
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    Ok((text, out.status.code().unwrap_or(-1)))
}

/// The session's journal text: what a tool said is recorded there.
fn journal(kb: &Path, session: &str) -> String {
    let file = kb.join(format!(".git/writfold/journal/session-{session}.jsonl"));
    std::fs::read_to_string(file).unwrap_or_default()
}

fn call(tool: &str, kind: &str, subject: &str, args: &str) -> String {
    format!(
        "{{\"call\": {{\"tool\": \"{tool}\", \"kind\": \"{kind}\", \"subject\": \"{subject}\", \"args\": \"{args}\"}}}}"
    )
}

#[test]
fn a_candidate_is_checked_posted_with_its_exact_bytes_and_cannot_be_posted_twice() -> TestResult {
    let (_dir, kb, run, id) = world("posts")?;
    let route = "sh post.sh";
    let script = format!(
        "{{\"prompt\": \"Post the summary.\", \"turns\": [[{}], [{}], [{}], [\"done\"]]}}",
        call("deliver", "deliver", &id, ""),
        call("publish", "publish", &id, route),
        call("publish", "publish", &id, route),
    );
    let (text, _) = agent(&kb, &run, "s-posts", &script)?;
    assert!(text.contains("● Deliver"), "{text}");
    let sent = std::fs::read(kb.join("sent.txt"))?;
    assert_eq!(sent, TEXT.as_bytes(), "the route got exactly the candidate");
    assert!(
        text.contains("refused at publish") && text.contains("recorded as posted"),
        "the second publish is refused: {text}"
    );
    Ok(())
}

#[test]
fn a_post_typed_into_run_is_judged_and_a_foreign_body_is_refused() -> TestResult {
    let (_dir, kb, run, _) = world("typed")?;
    let typed = "sh post.sh --text 'something the model wrote'";
    let script = format!(
        "{{\"prompt\": \"Post it.\", \"turns\": [[{}], [\"done\"]]}}",
        call("run", "shell", typed, "")
    );
    let (text, _) = agent(&kb, &run, "s-typed", &script)?;
    assert!(
        text.contains("✗ refused") && text.contains("delivery guard"),
        "{text}"
    );
    assert!(!kb.join("sent.txt").exists(), "nothing was sent: {text}");
    Ok(())
}

#[test]
fn an_mcp_route_is_sent_by_the_host_with_the_candidates_exact_bytes() -> TestResult {
    let (_dir, kb, run, id) = world_with("mcp", "mcp__fake__post: mode=slack-summary field=text")?;
    let record = kb.join("mcp-record");
    let fixture = format!("{}/tests/fixtures/fake_mcp.py", env!("CARGO_MANIFEST_DIR"));
    let extra = format!(
        "[mcp.fake]\ncommand = [\"python3\", \"{fixture}\", \"good\", \"{}\"]\n",
        record.display()
    );
    let route = "mcp__fake__post";
    let script = format!(
        "{{\"prompt\": \"Post the summary.\", \"turns\": [[{}], [{}], [\"done\"]]}}",
        call("publish", "publish", &id, route),
        call("publish", "publish", &id, route),
    );
    let (text, _) = agent_with(&kb, &run, "s-mcp", &script, &extra)?;
    assert_eq!(
        std::fs::read(&record)?,
        TEXT.as_bytes(),
        "the server got exactly the candidate: {text}"
    );
    let journal = journal(&kb, "s-mcp");
    assert!(
        journal.contains("reply: posted") && journal.contains("call sha256:"),
        "the receipt holds the reply and the call digest: {journal}"
    );
    assert!(
        text.contains("refused at publish") && text.contains("recorded as posted"),
        "the second publish is refused: {text}"
    );
    Ok(())
}

#[test]
fn an_mcp_route_with_no_server_in_the_operators_file_sends_nothing() -> TestResult {
    let (_dir, kb, run, id) =
        world_with("mcp-none", "mcp__fake__post: mode=slack-summary field=text")?;
    let script = format!(
        "{{\"prompt\": \"Post it.\", \"turns\": [[{}], [\"done\"]]}}",
        call("publish", "publish", &id, "mcp__fake__post"),
    );
    let (text, _) = agent(&kb, &run, "s-mcp-none", &script)?;
    let journal = journal(&kb, "s-mcp-none");
    assert!(
        journal.contains("is not in the operator's harness file"),
        "{text}\n{journal}"
    );
    Ok(())
}
