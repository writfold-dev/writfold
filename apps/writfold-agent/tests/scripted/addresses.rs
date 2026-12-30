//! Scripted acceptance tests for `read` addresses (#1743):
//! - read a file at `HEAD~1` with no shell command;
//! - `edit` after only `read git:HEAD~1:PATH` is judged as an edit after no read;
//! - `read kb:ID` reads a KB record directly;
//! - unknown `<scheme>:` is refused naming all known address schemes;
//! - `git:REV:PATH` is judged as a read of the work tree by guard rules.
use super::*;

#[test]
fn read_addresses_git_kb_and_unknown_scheme_in_scripted_session() -> TestResult {
    let (_dir, kb, run) = world("read-addresses")?;
    // Seed a KB asset record and a second commit modifying `src/config.rs`.
    put(
        &kb.join("inventory/assets/demo-service.md"),
        "---\nschema: writfold-record/1\nkind: asset\nid: demo-service\ntitle: Demo Service\nstatus: active\nowner: team\n---\nService details.\n",
    )?;
    put(
        &kb.join("src/config.rs"),
        "pub const DEFAULT_MS: u64 = 10;\npub const MAX_MS: u64 = 50;\npub const RETRIES: u8 = 3;\n",
    )?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "second commit"])?;
    std::fs::remove_file(kb.join(".writfold/guards/look-it-up.toml"))?;

    let script = serde_json::json!({
        "prompt": "Inspect old config, edit, check KB, and test unknown scheme.",
        "turns": [
            // Guard rule requires `docs/rust.md` before reading `src/**`:
            // `git:HEAD~1:src/config.rs` must be judged as a read of `src/config.rs`.
            [{"call": {"tool": "read", "kind": "read", "subject": "git:HEAD~1:src/config.rs"}}],
            [{"call": {"tool": "read", "kind": "read", "subject": "docs/rust.md"}}],
            // Now `git:HEAD~1:src/config.rs` succeeds without any `run` command.
            [{"call": {"tool": "read", "kind": "read", "subject": "git:HEAD~1:src/config.rs"}}],
            // Whole-file `write` of `src/config.rs` after only reading `git:HEAD~1:src/config.rs`
            // has NO work-tree view and is refused until the real work-tree file is read (#1584, #1736, #1743).
            [{"call": {"tool": "edit", "kind": "write", "subject": "src/config.rs",
                       "args": r#"{"write":"pub const DEFAULT_MS: u64 = 11;\npub const MAX_MS: u64 = 50;\npub const RETRIES: u8 = 3;\n"}"#}}],
            // Read the work-tree file and the same whole-file `write` succeeds.
            [{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs"}}],
            [{"call": {"tool": "edit", "kind": "write", "subject": "src/config.rs",
                       "args": r#"{"write":"pub const DEFAULT_MS: u64 = 11;\npub const MAX_MS: u64 = 50;\npub const RETRIES: u8 = 3;\n"}"#}}],
            // Read KB record via `kb:demo-service`.
            [{"call": {"tool": "read", "kind": "read", "subject": "kb:demo-service"}}],
            // Unknown scheme refused naming known schemes.
            [{"call": {"tool": "read", "kind": "read", "subject": "ftp:some/file"}}],
            [{"text": "Checked all addresses."}, "done"]
        ]
    });
    put(&script_of(&kb), &script.to_string())?;
    let (said, code) = agent(&kb, &run, "s-addr")?;
    assert_eq!(code, 0, "{said}");
    assert!(!said.contains("Run("), "no shell command may run:\n{said}");
    in_order(
        &said,
        &[
            // Pre-tool judged `git:HEAD~1:src/config.rs` against `src/**` rule.
            "✗ refused at pre-tool by rule guidelines-first",
            "● Read(docs/rust.md)",
            "● Read(git:HEAD~1:src/config.rs)",
            "complete · L1-L3",
            // Whole-file write after only git revision read is refused as unread.
            "Edit(src/config.rs)",
            "nothing written",
            // After real work-tree read, write applies.
            "● Read(src/config.rs)",
            "Edit(src/config.rs)",
            "edited · L1",
            // KB address read succeeds.
            "● Read(kb:demo-service)",
            // Unknown address refused naming known schemes.
            "unknown read address",
            "git:<rev>:<path>",
            "Checked all addresses.",
            "status: done",
        ],
    );
    // Verify ledger recorded `git:HEAD~1:src/config.rs` (witnessing the revision)
    // and that `src/config.rs` was edited only after the real work-tree read.
    let ledger = std::fs::read_to_string(kb.join(".git/writfold/sessions/s-addr.jsonl"))?;
    assert!(
        ledger.contains("\"git:HEAD~1:src/config.rs\""),
        "ledger should witness git revision read:\n{ledger}"
    );
    let config = std::fs::read_to_string(kb.join("src/config.rs"))?;
    assert!(config.contains("DEFAULT_MS: u64 = 11"), "{config}");
    Ok(())
}
