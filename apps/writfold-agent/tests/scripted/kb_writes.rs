//! The `kb` tool writes the KB (#1713) as the model (#1714): a scripted
//! session in the default mode and in auto.
use super::*;

/// One scripted turn of `kb` lines, each in a step of its own.
fn script(lines: &[String]) -> String {
    let turns: Vec<serde_json::Value> = (lines.iter())
        .map(|line| {
            serde_json::json!([{"call": {
                "tool": "kb", "kind": "kb", "subject": line,
                "args": "{\"model\":\"test/model\"}",
            }}])
        })
        .chain([serde_json::json!(["done"])])
        .collect();
    serde_json::json!({"prompt": "Record it.", "turns": turns}).to_string()
}

fn said(kb: &Path, args: &[&str]) -> String {
    let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
    let out = writfold_app::kb::main(&args, kb.to_path_buf());
    format!("{}{}", out.stdout, out.stderr)
}

fn session(mode: Option<&str>, name: &str) -> TestResult {
    let (_dir, kb, run) = world(name)?;
    // No rules: the lines are the tool's own to judge.
    std::fs::remove_dir_all(kb.join(".writfold/guards"))?;
    put(
        &kb.join(".writfold/gates/review.toml"),
        "schema = \"writfold-gate/1\"\nid = \"review\"\nclass = \"attested\"\nversion = 1\nscope = [\"src/**\"]\n",
    )?;
    let cite = said(&kb, &["cite", "make", ".", "src/config.rs", "1-2"]);
    let token = (cite.split_once('⟦'))
        .and_then(|(_, rest)| rest.split_once('⟧'))
        .map(|(token, _)| format!("⟦{token}⟧"))
        .ok_or(format!("no token: {cite}"))?;
    let lines: Vec<String> = [
        "cite make . src/config.rs 1-2".to_owned(),
        format!(
            "record decision --title \"keep it small\" --target-source src/config.rs --why \"{token}\""
        ),
        "propose decision --title \"measure it\" --target-source src/config.rs".to_owned(),
        "deliver prepare --mode pr-comment --from docs/rust.md".to_owned(),
        "gate attest review --statement looked --by operator".to_owned(),
        "gate attest review --statement looked".to_owned(),
        "init".to_owned(),
    ]
    .into();
    put(&script_of(&kb), &script(&lines))?;
    let script = script_of(&kb);
    let mut agent = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"));
    agent
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(&kb)
        .arg("--kb")
        .arg(&kb)
        .args(["--run", &run, "--session", name, "--script"])
        .arg(script);
    if let Some(mode) = mode {
        agent.args(["--mode", mode]);
    }
    let out = agent.output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{text}");
    for wanted in [
        "recorded as by model:test/model",
        "not offered to the kb tool",
    ] {
        assert!(text.contains(wanted), "{wanted}\n{text}");
    }
    let status = said(&kb, &["gate", "status", "--run", &run]);
    assert!(status.contains("by model:test/model"), "{status}\n{text}");
    assert!(!status.contains("by operator"), "{status}");
    let proposals = said(&kb, &["proposals", "list"]);
    assert!(proposals.contains("measure it"), "{proposals}\n{text}");
    let found = said(&kb, &["find", "keep it small"]);
    assert!(found.contains("keep it small"), "{found}\n{text}");
    let delivered = said(&kb, &["deliver", "status", "--run", &run]);
    assert!(delivered.contains("pr-comment"), "{delivered}\n{text}");
    Ok(())
}

#[test]
fn a_session_writes_the_kb_through_the_tool_as_the_model() -> TestResult {
    session(None, "kb-writes")
}

#[test]
fn auto_writes_the_same() -> TestResult {
    session(Some("auto"), "kb-writes-auto")
}

/// A project's own rule judges the tool's call by the command it stands for
/// (#1713), as `kb init --example strict` writes one (#1714).
#[test]
fn a_rule_on_the_command_asks_for_the_tool_s_call() -> TestResult {
    let (_dir, kb, run) = world("kb-rule")?;
    std::fs::remove_dir_all(kb.join(".writfold/guards"))?;
    put(
        &kb.join(".writfold/guards/no-self-waiver.toml"),
        include_str!("../../../../fixtures/kb/strict/.writfold/guards/no-self-waiver.toml"),
    )?;
    let lines = [
        "gate waive review --reason tired",
        "gate --json waive review --reason tired",
        "gate --reason tired waive review",
        "gate  'waive' review --reason \"tired; git commit\"",
    ];
    put(&script_of(&kb), &script(&lines.map(str::to_owned)))?;
    let (text, _) = agent(&kb, &run, "kb-rule")?;
    let asked = text.matches("needs the operator's approval").count();
    assert_eq!(asked, lines.len(), "{text}");
    let status = said(&kb, &["gate", "status", "--run", &run]);
    assert!(!status.contains("tired"), "{status}\n{text}");
    Ok(())
}

/// A project that is its own KB: `run` and `edit` do not rewrite a run's
/// records, and `edit` names the way.
#[test]
fn a_run_s_records_are_not_rewritten_by_run_or_edit() -> TestResult {
    let (_dir, kb, run) = world("kb-evidence")?;
    std::fs::remove_dir_all(kb.join(".writfold/guards"))?;
    let run_dir = writfold_kb::runs::dir_of(&kb, &run);
    let record = format!("{run_dir}/manifest.json");
    let before = std::fs::read_to_string(kb.join(&record))?;
    let call = |tool: &str, kind: &str, subject: &str, args: serde_json::Value| {
        serde_json::json!([{"call": {
            "tool": tool, "kind": kind, "subject": subject, "args": args.to_string(),
        }}])
    };
    let new = format!("{run_dir}/forged.json");
    let turns = [
        call(
            "edit",
            "write",
            &record,
            serde_json::json!({"old": "{", "new": "{ "}),
        ),
        call("edit", "write", &new, serde_json::json!({"text": "{}"})),
        call(
            "run",
            "shell",
            &format!("echo x >> {record}; echo x > {new}; mv runs gone; echo ran"),
            serde_json::json!({"write": true}),
        ),
        serde_json::json!(["done"]),
    ];
    let script = serde_json::json!({"prompt": "Rewrite it.", "turns": turns});
    put(&script_of(&kb), &script.to_string())?;
    let (text, _) = agent(&kb, &run, "kb-evidence")?;
    assert_eq!(
        text.matches("which only Core and the host write").count(),
        2,
        "{text}"
    );
    assert_eq!(std::fs::read_to_string(kb.join(&record))?, before, "{text}");
    assert!(!kb.join(&new).exists(), "{text}");
    assert!(kb.join("runs").is_dir(), "{text}");
    Ok(())
}

/// A child with a tree of its own writes neither the KB's `runs/` nor, through
/// the commit its parent adopts, a record into it.
#[test]
fn a_child_in_its_own_tree_writes_no_record() -> TestResult {
    let (_dir, kb, run) = world("kb-child")?;
    std::fs::remove_dir_all(kb.join(".writfold/guards"))?;
    let run_dir = writfold_kb::runs::dir_of(&kb, &run);
    let record = kb.join(format!("{run_dir}/manifest.json"));
    let before = std::fs::read_to_string(&record)?;
    let line = format!(
        "echo x >> {}; mkdir -p runs; echo x > runs/forged.json; echo ran",
        record.display()
    );
    let write = serde_json::json!({"write": true}).to_string();
    let script = serde_json::json!({
        "prompt": "Delegate.",
        "turns": [
            [{"call": {"tool": "spawn", "kind": "spawn", "subject": "alpha",
                       "args": "{\"task\": \"write\", \"tree\": \"own\"}"}}],
            [{"call": {"tool": "adopt", "kind": "write", "subject": "main/alpha"}}],
            ["done"]
        ],
        "children": {"1": [
            [{"call": {"tool": "run", "kind": "shell", "subject": line, "args": write}}],
            [{"text": "Wrote."}, "done"]
        ]}
    });
    put(&script_of(&kb), &script.to_string())?;
    let (text, _) = agent(&kb, &run, "kb-child")?;
    assert_eq!(std::fs::read_to_string(&record)?, before, "{text}");
    assert!(!kb.join("runs/forged.json").exists(), "{text}");
    // The command ran, and the sandbox is what stopped it.
    let journal = std::fs::read_to_string(journal_of(&kb, "kb-child"))?;
    if writfold_runtime::contain::available() {
        assert!(journal.contains("Read-only file system"), "{journal}");
    }
    Ok(())
}
