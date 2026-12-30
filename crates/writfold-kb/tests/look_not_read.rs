//! #1591: a look is not a read under Claude Code's built-in binding and
//! under a custom binding file with `file_read_text`, with a planted-miswire
//! wiring test for the built-in host.
mod support;

use serde_json::{Value, json};
use std::path::Path;
use support::{NOW, TestResult, World, ready};
use writfold_kb::guard::binding::{self, Binding};
use writfold_kb::guard::check::Args;
use writfold_kb::guard::event::Kind;
use writfold_kb::guard::{ledger, record};
use writfold_kb::hook::{HookEnv, run};

const PNG_RULE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"png\"\nevent = \"pre-tool-use\"\ntools = [\"Edit\"]\npaths = [\"**/*.rs\"]\nrequire = [\"saw:file.read:docs/*.png\"]\naction = \"deny\"\n";
const WHOLE_RULE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"png\"\nevent = \"pre-tool-use\"\ntools = [\"Edit\"]\npaths = [\"**/*.rs\"]\nrequire = [\"saw:file.read.whole:docs/*.png\"]\naction = \"deny\"\n";
const WITH_TEXT: &str = "schema = \"writfold-harness/1\"\nid = \"with-text\"\nsession = \"sessionId\"\ntool = \"toolName\"\ninput = \"args\"\noutput = \"reply\"\nfile_read = [\"view: path\"]\nfile_read_text = [\"view: type text\"]\nreports = [\"file.read\"]\n";
const WITHOUT_TEXT: &str = "schema = \"writfold-harness/1\"\nid = \"no-text\"\nsession = \"sessionId\"\ntool = \"toolName\"\ninput = \"args\"\noutput = \"reply\"\nfile_read = [\"view: path\"]\nreports = [\"file.read\"]\n";

fn put(path: &Path, bytes: &[u8]) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, bytes)?;
    Ok(())
}

fn env(w: &World) -> HookEnv {
    HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    }
}

fn edit(w: &World, session: &str) -> Option<String> {
    let input = json!({"file_path": w.code.join("src/lib.rs").display().to_string(),
        "old_string": "a", "new_string": "b"});
    let e = json!({"session_id": session, "cwd": w.code.display().to_string(),
        "hook_event_name": "PreToolUse", "tool_name": "Edit", "tool_input": input});
    let out = run("pre-tool-use", &e.to_string(), &env(w));
    let v: Value = serde_json::from_str(&out.stdout).unwrap_or(Value::Null);
    let d = &v["hookSpecificOutput"];
    (d["permissionDecision"] == "deny").then(|| {
        d["permissionDecisionReason"]
            .as_str()
            .unwrap_or("")
            .to_owned()
    })
}

fn post_read(w: &World, session: &str, file: &str, reply_type: &str) {
    let e = json!({
        "session_id": session,
        "cwd": w.code.display().to_string(),
        "hook_event_name": "PostToolUse",
        "tool_name": "Read",
        "tool_input": {"file_path": file},
        "tool_response": {"type": reply_type, "file": {"filePath": file}}
    });
    run("post-tool-use", &e.to_string(), &env(w));
}

#[test]
fn claude_code_look_is_unmet_with_exact_wording_and_text_meets() -> TestResult {
    let w = ready()?;
    put(&w.kb.join(".writfold/guards/png.toml"), PNG_RULE.as_bytes())?;
    let pic = w.code.join("docs/a.png");
    put(&pic, b"\x89PNG\r\n\x1a\nPAYLOAD")?;
    let file = pic.display().to_string();

    for kind in ["image", "pdf", "notebook", "future-kind"] {
        let s = format!("look-{kind}");
        post_read(&w, &s, &file, kind);
        let ledger_text =
            std::fs::read_to_string(w.kb.join(format!(".git/writfold/sessions/{s}.jsonl")))?;
        assert!(ledger_text.contains("\"kind\":\"tool\""), "{ledger_text}");
        assert!(
            ledger_text.contains("\"path\":\"docs/a.png\""),
            "{ledger_text}"
        );
        assert!(
            !ledger_text.contains("\"kind\":\"file.read\""),
            "{ledger_text}"
        );
        let refused = edit(&w, &s).ok_or("a look met saw:file.read")?;
        let exact = "saw:file.read:docs/*.png is not met: docs/a.png was looked at, and a look is not a read. Nothing the agent can do meets this for a picture: narrow the rule's glob, or set the rule to mode = \"audit\".";
        assert!(refused.contains(exact), "{refused}");
    }

    // A text file under the same glob meets the rule when reply type is "text".
    post_read(&w, "text-ok", &file, "text");
    assert_eq!(edit(&w, "text-ok"), None);

    // saw:file.read.whole: stays unmet for a look.
    put(
        &w.kb.join(".writfold/guards/png.toml"),
        WHOLE_RULE.as_bytes(),
    )?;
    post_read(&w, "whole-look", &file, "image");
    assert!(edit(&w, "whole-look").is_some());
    Ok(())
}

/// Wiring test with a planted miswire for the Claude Code built-in host (#1591):
/// if a non-text reply were recorded as `file.read`, the invariant fails.
#[test]
fn wiring_claude_code_non_text_reply_is_never_file_read() -> TestResult {
    let event: serde_json::Map<String, Value> = serde_json::from_value(json!({
        "session_id": "s1",
        "cwd": "/repo",
        "hook_event_name": "PostToolUse",
        "tool_name": "Read",
        "tool_input": {"file_path": "/repo/docs/a.png"},
        "tool_response": {"type": "image", "file": {"type": "image/png"}}
    }))?;
    let check_host = |miswire: bool| -> bool {
        let mut site = Binding::claude_code().read_result(&event, "hook");
        if miswire {
            site.kind = Kind::FileRead;
        }
        site.kind == Kind::Tool
            && site.looked
            && site.subject.as_deref() == Some("/repo/docs/a.png")
    };
    assert!(
        check_host(false),
        "real Claude Code binding must record image as plain tool call"
    );
    assert!(
        !check_host(true),
        "planted miswire (recording as file.read) must fail the check"
    );
    Ok(())
}

#[test]
fn custom_binding_file_read_text_and_validation() -> TestResult {
    let w = ready()?;
    put(&w.kb.join(".writfold/guards/png.toml"), PNG_RULE.as_bytes())?;
    put(
        &w.kb.join(".writfold/harness/with-text.toml"),
        WITH_TEXT.as_bytes(),
    )?;
    put(
        &w.kb.join(".writfold/harness/no-text.toml"),
        WITHOUT_TEXT.as_bytes(),
    )?;
    let pic = w.code.join("docs/a.png");
    put(&pic, b"\x89PNG\r\n\x1a\nPAYLOAD")?;
    let raw = json!({
        "sessionId": "b1",
        "toolName": "view",
        "args": {"path": pic.display().to_string()},
        "reply": {"type": "image"}
    });
    // With `file_read_text`, image reply is recorded as plain tool call (unmet).
    let args = |harness: &str, session: &str| Args {
        from_event: Some(raw.to_string()),
        harness: Some(harness.into()),
        session: Some(session.into()),
        ..Args::default()
    };
    let out = record::run(&args("with-text", "b-with"), &env(&w));
    assert_eq!(out.exit, 0, "{}", out.stderr);
    let log = ledger::read(&w.kb.join(".git/writfold/sessions/b-with.jsonl"));
    assert_eq!(log.lines.len(), 1);
    assert_eq!(log.lines[0].kind, Some(Kind::Tool));
    assert_eq!(log.lines[0].path.as_deref(), Some("docs/a.png"));
    assert!(edit(&w, "b-with").is_some());

    // Without `file_read_text`, the same event records as `file.read` as before.
    let out = record::run(&args("no-text", "b-without"), &env(&w));
    assert_eq!(out.exit, 0, "{}", out.stderr);
    let log = ledger::read(&w.kb.join(".git/writfold/sessions/b-without.jsonl"));
    assert_eq!(log.lines.len(), 1);
    assert_eq!(log.lines[0].kind, Some(Kind::FileRead));

    // Malformed `file_read_text` entries are refused by binding::check.
    let bad_form = WITH_TEXT.replace("view: type text", "view: type");
    assert!(binding::check(&bad_form, "with-text", "with-text.toml").is_err());
    let bad_tool = WITH_TEXT.replace("view: type text", "other: type text");
    assert!(binding::check(&bad_tool, "with-text", "with-text.toml").is_err());
    let dup = WITH_TEXT.replace(
        "[\"view: type text\"]",
        "[\"view: type text\", \"view: kind text\"]",
    );
    assert!(binding::check(&dup, "with-text", "with-text.toml").is_err());
    Ok(())
}
