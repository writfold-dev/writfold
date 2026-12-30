//! The session ledger's second slice (#186): `saw:file.read` bound to the
//! file's bytes at read time, `saw:spawn`, `saw:tool`, the `saw_since`
//! and `saw_by` keys, `agents` on rules, and the actor in the guard log.
//! A read of a range meets `saw:file.read:` as a whole read does, and a
//! line written by `guard record --kind file.read` meets it too (#372).
mod support;

use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use std::path::Path;
use support::{NOW, TestResult, World, ready};
use writfold_kb::guard::check::Args;
use writfold_kb::guard::{record, rules};
use writfold_kb::hook::{HookEnv, run};

const RULE: &str =
    "schema = \"writfold-guard-rule/1\"\nevent = \"pre-tool-use\"\naction = \"deny\"\n";

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

fn rule(w: &World, id: &str, body: &str) -> TestResult {
    let text = format!("{RULE}id = \"{id}\"\n{body}");
    put(&w.kb.join(format!(".writfold/guards/{id}.toml")), &text)
}

fn env(w: &World) -> HookEnv {
    HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    }
}

/// Who makes a call: the main conversation, or an agent and its type.
#[derive(Clone, Copy)]
enum By<'a> {
    Main,
    Agent(&'a str, Option<&'a str>),
}

fn event(w: &World, name: &str, tool: &str, input: &Value, by: By<'_>) -> String {
    let mut e = json!({"session_id": "s2", "cwd": w.code.display().to_string(),
        "hook_event_name": name, "tool_name": tool, "tool_input": input});
    if let By::Agent(id, kind) = by {
        e["agent_id"] = id.into();
        if let Some(kind) = kind {
            e["agent_type"] = kind.into();
        }
    }
    e.to_string()
}

/// The reason a call was refused, `None` when it passed.
fn ask(w: &World, tool: &str, input: Value, by: By<'_>) -> Option<String> {
    let out = run(
        "pre-tool-use",
        &event(w, "PreToolUse", tool, &input, by),
        &env(w),
    );
    let v: Value = serde_json::from_str(&out.stdout).unwrap_or(Value::Null);
    let decision = &v["hookSpecificOutput"]["permissionDecision"];
    (decision == "deny").then(|| v["hookSpecificOutput"]["permissionDecisionReason"].to_string())
}

fn ran(w: &World, tool: &str, input: Value, by: By<'_>) {
    let mut e: Value =
        serde_json::from_str(&event(w, "PostToolUse", tool, &input, by)).unwrap_or(Value::Null);
    if tool == "Read" {
        e["tool_response"] = json!({"type": "text"});
    }
    run("post-tool-use", &e.to_string(), &env(w));
}

fn edit(w: &World) -> Value {
    json!({"file_path": w.code.join("src/lib.rs").display().to_string(),
        "old_string": "a", "new_string": "b"})
}

#[test]
fn a_read_counts_only_while_the_file_is_unchanged() -> TestResult {
    let w = ready()?;
    let guide = w.code.join("docs/rust.md");
    put(&guide, "# Rust\n")?;
    rule(
        &w,
        "guide",
        "tools = [\"Edit\"]\npaths = [\"**/*.rs\"]\nrequire = [\"saw:file.read:docs/*.md\"]\n",
    )?;
    let refused = ask(&w, "Edit", edit(&w), By::Main).ok_or("an edit first passed")?;
    assert!(
        refused.contains("has not reported a read of docs/*.md"),
        "{refused}"
    );
    assert!(refused.contains("next: read docs/*.md"), "{refused}");
    let read = json!({"file_path": guide.display().to_string()});
    ran(&w, "Read", read.clone(), By::Main);
    assert_eq!(ask(&w, "Edit", edit(&w), By::Main), None);
    let line = std::fs::read_to_string(w.kb.join(".git/writfold/sessions/s2.jsonl"))?;
    assert!(line.contains("\"path\":\"docs/rust.md\""), "{line}");
    assert!(line.contains("\"digest\":\"sha256:"), "{line}");
    assert!(
        !line.contains("# Rust"),
        "file contents are never written: {line}"
    );
    put(&guide, "# Rust, amended\n")?;
    let stale = ask(&w, "Edit", edit(&w), By::Main).ok_or("a stale read passed")?;
    assert!(
        stale.contains("reported a read of docs/rust.md") && stale.contains("has changed since"),
        "{stale}"
    );
    ran(&w, "Read", read, By::Main);
    assert_eq!(ask(&w, "Edit", edit(&w), By::Main), None);
    Ok(())
}

/// A rule that holds an edit of Rust code until `docs/*.md` was read,
/// and the guide it names.
fn guide_rule(w: &World) -> TestResult<std::path::PathBuf> {
    let guide = w.code.join("docs/rust.md");
    put(&guide, "# Rust\n\nline 3\nline 4\nline 5\n")?;
    rule(
        w,
        "guide",
        "tools = [\"Edit\"]\npaths = [\"**/*.rs\"]\nrequire = [\"saw:file.read:docs/*.md\"]\n",
    )?;
    Ok(guide)
}

#[test]
fn a_read_of_a_range_meets_the_requirement_and_records_the_whole_file() -> TestResult {
    let w = ready()?;
    let guide = guide_rule(&w)?;
    assert!(ask(&w, "Edit", edit(&w), By::Main).is_some());
    let ranged = json!({"file_path": guide.display().to_string(), "offset": 2, "limit": 1});
    ran(&w, "Read", ranged, By::Main);
    assert_eq!(ask(&w, "Edit", edit(&w), By::Main), None);
    let text = std::fs::read_to_string(w.kb.join(".git/writfold/sessions/s2.jsonl"))?;
    let line: Value = serde_json::from_str(text.lines().last().unwrap_or(""))?;
    let whole = Sha256::digest(std::fs::read(&guide)?);
    let hex: String = whole.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(line["digest"], format!("sha256:{hex}"), "{line}");
    assert_eq!(line["via"], "hook:claude-code", "{line}");
    Ok(())
}

#[test]
fn a_read_recorded_by_flags_meets_the_requirement_and_names_its_reporter() -> TestResult {
    let w = ready()?;
    let guide = guide_rule(&w)?;
    ran(
        &w,
        "Bash",
        json!({"command": format!("cat {}", guide.display())}),
        By::Main,
    );
    let shell = ask(&w, "Edit", edit(&w), By::Main).ok_or("a cat met saw:file.read")?;
    assert!(
        shell.contains("has not reported a read of docs/*.md")
            && shell.contains("next: read docs/*.md through the harness's read tool"),
        "{shell}"
    );
    let args = Args {
        kind: Some("file.read".into()),
        path: Some("docs/rust.md".into()),
        session: Some("s2".into()),
        cwd: Some(w.code.display().to_string()),
        ..Args::default()
    };
    let rec = record::run(&args, &env(&w));
    assert_eq!(rec.exit, 0, "{}", rec.stderr);
    assert_eq!(rec.stdout, "recorded: file.read docs/rust.md\n");
    assert_eq!(ask(&w, "Edit", edit(&w), By::Main), None);
    let text = std::fs::read_to_string(w.kb.join(".git/writfold/sessions/s2.jsonl"))?;
    let line: Value = serde_json::from_str(text.lines().last().unwrap_or(""))?;
    assert_eq!(line["via"], "record:flags", "{line}");
    assert_eq!(line["kind"], "file.read", "{line}");
    assert_eq!(line["path"], "docs/rust.md", "{line}");
    assert_eq!(line["actor"], "main", "{line}");
    put(&guide, "# Rust, amended\n")?;
    assert!(ask(&w, "Edit", edit(&w), By::Main).is_some());
    Ok(())
}

#[test]
fn a_reviewer_spawn_anywhere_in_the_session_meets_a_cover_rule() -> TestResult {
    let w = ready()?;
    rule(
        &w,
        "review",
        "commands = [\"writfold kb gate cover review\"]\nrequire = [\"saw:spawn:reviewer\"]\nsaw_by = \"session\"\n",
    )?;
    let cover =
        json!({"command": "writfold kb gate cover review --item errors --supported --by agent"});
    let refused = ask(&w, "Bash", cover.clone(), By::Main).ok_or("cover passed")?;
    assert!(
        refused.contains("a spawn of a reviewer agent by anyone in the session"),
        "{refused}"
    );
    assert!(
        refused.contains("next: spawn a reviewer agent"),
        "{refused}"
    );
    ran(
        &w,
        "Agent",
        json!({"subagent_type": "worker", "prompt": "p"}),
        By::Main,
    );
    assert!(ask(&w, "Bash", cover.clone(), By::Main).is_some());
    ran(
        &w,
        "Agent",
        json!({"subagent_type": "reviewer", "prompt": "p"}),
        By::Main,
    );
    assert_eq!(ask(&w, "Bash", cover.clone(), By::Main), None);
    assert_eq!(
        ask(&w, "Bash", cover, By::Agent("a9", Some("worker"))),
        None
    );
    Ok(())
}

#[test]
fn a_tool_call_since_the_session_began_survives_a_cut() -> TestResult {
    let w = ready()?;
    rule(
        &w,
        "searched",
        "tools = [\"Write\"]\nrequire = [\"saw:tool:WebSearch\"]\nsaw_since = \"session\"\n",
    )?;
    let write = json!({"file_path": w.code.join("NOTES.md").display().to_string(), "content": "x"});
    assert!(ask(&w, "Write", write.clone(), By::Main).is_some());
    ran(&w, "WebSearch", json!({"query": "q"}), By::Main);
    let compact = json!({"session_id": "s2", "cwd": w.code.display().to_string(),
        "hook_event_name": "PreCompact", "trigger": "auto"});
    run("pre-compact", &compact.to_string(), &env(&w));
    assert_eq!(ask(&w, "Write", write, By::Main), None);
    Ok(())
}

#[test]
fn agents_leave_an_excluded_type_out_and_doubt_keeps_the_rule() -> TestResult {
    let w = ready()?;
    rule(
        &w,
        "no-push",
        "commands = [\"git push\"]\nagents = [\"*\", \"!reviewer\"]\nrequire = [\"saw:shell:writfold kb gate lines\"]\n",
    )?;
    let push = json!({"command": "git push"});
    assert!(ask(&w, "Bash", push.clone(), By::Main).is_some());
    assert_eq!(
        ask(&w, "Bash", push.clone(), By::Agent("r1", Some("reviewer"))),
        None
    );
    assert!(ask(&w, "Bash", push.clone(), By::Agent("w1", Some("worker"))).is_some());
    assert!(ask(&w, "Bash", push, By::Agent("x1", None)).is_some());
    let log = std::fs::read_to_string(w.kb.join(".git/writfold/guard-log.jsonl"))?;
    assert!(
        log.contains("\"actor\":\"w1\",\"actor_type\":\"worker\""),
        "{log}"
    );
    assert!(
        log.contains("\"actor\":\"main\",\"actor_type\":\"main\""),
        "{log}"
    );
    Ok(())
}

#[test]
fn the_new_keys_are_checked() {
    let parse = |body: &str| {
        let text = format!("{RULE}id = \"r\"\n{body}");
        rules::parse(&text, "r", ".writfold/guards/r.toml").map_err(|r| format!("{r:?}"))
    };
    let ok = parse(
        "tools = [\"Edit\"]\nrequire = [\"saw:spawn:reviewer\", \"saw:tool:Grep\", \"saw:file.read:docs/**\"]\nsaw_since = \"session\"\nsaw_by = \"session\"\nagents = [\"main\"]\n",
    );
    assert!(ok.is_ok(), "{ok:?}");
    let no_saw = parse("tools = [\"Edit\"]\nrequire = [\"gates.met\"]\nsaw_by = \"session\"\n");
    assert!(no_saw.is_err_and(|e| e.contains("requires saw:")));
    let bad = parse("tools = [\"Edit\"]\nrequire = [\"saw:shell:ls\"]\nsaw_since = \"turn\"\n");
    assert!(bad.is_err_and(|e| e.contains("unknown saw_since")));
    let only = parse("tools = [\"Edit\"]\nrequire = [\"gates.met\"]\nagents = [\"!reviewer\"]\n");
    assert!(only.is_err_and(|e| e.contains("only exclusions")));
    let stop = "schema = \"writfold-guard-rule/1\"\nid = \"r\"\nevent = \"stop\"\nrequire = [\"gates.met\"]\nagents = [\"main\"]\n";
    let stop = rules::parse(stop, "r", ".writfold/guards/r.toml").map_err(|r| format!("{r:?}"));
    // `agents` names whose stop a stop rule judges (#720).
    assert!(stop.is_ok_and(|r| r.agents == ["main"]));
}
