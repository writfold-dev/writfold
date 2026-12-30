//! First-request byte accounting and child request trimming (#1066).
use super::*;
use crate::provider::{Endpoint, OpenAi, Secret};
use serde_json::Value;
use writfold_core::native::authority::Act;
use writfold_harness::{event::Released, id::AgentId, port::Model};

fn sample_model() -> Result<OpenAi, String> {
    let endpoint = Endpoint::new("http://127.0.0.1:1".into(), Secret::new(KEY.into())?);
    let mut model = OpenAi::new(endpoint, "gpt-6.3-astra".into());
    let agents_md = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../AGENTS.md"),
    )
    .unwrap_or_default();
    let brief_row = format!(
        "== PROJECT INSTRUCTIONS ==\n-- AGENTS.md (the project's) sha256:0 --\n{agents_md}\n== END =="
    );
    model.brief(&brief_row);
    model.child_brief(
        Some("== PROJECT INSTRUCTIONS ==\nProject instruction files available to read if needed: AGENTS.md\n== END =="),
        Some("== DECLARED IN THIS PROJECT ==\nSkills, loaded with `skill`:\n- rust: Rust rules\n== END =="),
        Some("== DECLARED IN THIS PROJECT ==\nAgent profiles, started with `spawn` and `profile`:\n- reviewer: Read-only reviewer\n== END =="),
    );
    Ok(model)
}

fn tool_names(body: &Value) -> Vec<String> {
    body["tools"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| t["name"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn read_only_child_never_gets_refused_tools_and_starts_under_budget() -> Result<(), String> {
    let mut model = sample_model()?;
    let main_prompt = [Released::Prompt {
        text: "inspect src/lib.rs".into(),
    }];
    model.assemble(AgentId::MAIN, &main_prompt);
    let main_raw = model.body(AgentId::MAIN);

    // 1. Read-only profile child ([Read, Report]).
    let ro_profile = AgentId(1);
    model.grants(ro_profile, &[Act::Read, Act::Report]);
    model.assemble(ro_profile, &main_prompt);
    let ro_raw = model.body(ro_profile);
    let ro_json: Value = serde_json::from_str(&ro_raw).map_err(|e| e.to_string())?;
    let ro_tools = tool_names(&ro_json);
    assert_eq!(ro_tools, vec!["read", "search", "report"]);
    for refused in [
        "edit", "adopt", "publish", "commit", "worktree", "run", "web", "spawn", "mail", "kb",
        "skill", "deliver", "ask",
    ] {
        assert!(!ro_tools.contains(&refused.to_owned()), "offered {refused}");
    }
    // Target: well under 3,000 tokens (~12,000 bytes) and <= 4,500 bytes.
    assert!(
        ro_raw.len() <= 4_500,
        "read-only profile child first request is {} bytes (target <= 4500)",
        ro_raw.len()
    );

    // 2. Child with no profile and no tree (plain read-only: fixed list 1).
    let plain_ro = AgentId(2);
    model.grants(plain_ro, &[Act::Read, Act::Kb, Act::Skill, Act::Mail]);
    model.assemble(plain_ro, &main_prompt);
    let plain_raw = model.body(plain_ro);
    let plain_json: Value = serde_json::from_str(&plain_raw).map_err(|e| e.to_string())?;
    let plain_tools = tool_names(&plain_json);
    assert_eq!(plain_tools, vec!["read", "search", "kb", "skill", "mail"]);
    for refused in ["edit", "worktree", "commit", "adopt", "run", "web", "spawn"] {
        assert!(
            !plain_tools.contains(&refused.to_owned()),
            "plain read-only child offered {refused}"
        );
    }

    // 3. Plain writing child (fixed list 2) & root (fixed list 3): nested prefixes.
    let plain_rw = AgentId(3);
    model.grants(
        plain_rw,
        &[
            Act::Read,
            Act::Kb,
            Act::Skill,
            Act::Mail,
            Act::Write,
            Act::Run,
        ],
    );
    model.assemble(plain_rw, &main_prompt);
    let rw_raw = model.body(plain_rw);
    let rw_json: Value = serde_json::from_str(&rw_raw).map_err(|e| e.to_string())?;
    let rw_tools = tool_names(&rw_json);
    assert_eq!(
        rw_tools,
        vec!["read", "search", "kb", "skill", "mail", "edit", "run"]
    );
    let main_json: Value = serde_json::from_str(&main_raw).map_err(|e| e.to_string())?;
    let main_tools = tool_names(&main_json);
    assert!(rw_tools.starts_with(&plain_tools));
    assert!(main_tools.starts_with(&rw_tools));

    // 4. Child with tree="own" profile ([Read, Write, Run, Report]).
    let own_tree = AgentId(4);
    model.grants(own_tree, &[Act::Read, Act::Write, Act::Run, Act::Report]);
    model.assemble(own_tree, &main_prompt);
    let own_raw = model.body(own_tree);
    let own_json: Value = serde_json::from_str(&own_raw).map_err(|e| e.to_string())?;
    let own_tools = tool_names(&own_json);
    assert_eq!(own_tools, vec!["read", "search", "edit", "run", "report"]);

    eprintln!(
        "=== AFTER #1066 ===\nmain: {} bytes (~{} tok)\nplain_ro: {} bytes (~{} tok)\nro_profile: {} bytes (~{} tok)\nown_tree: {} bytes (~{} tok)",
        main_raw.len(),
        main_raw.len() / 4,
        plain_raw.len(),
        plain_raw.len() / 4,
        ro_raw.len(),
        ro_raw.len() / 4,
        own_raw.len(),
        own_raw.len() / 4
    );
    assert!(ro_raw.len() < main_raw.len() / 4);
    Ok(())
}

#[test]
fn two_children_of_one_profile_send_byte_identical_prefix_up_to_task() -> Result<(), String> {
    let mut model = sample_model()?;
    let acts = [Act::Read, Act::Report];
    let rows: writfold_harness::profile::Rows = std::sync::Arc::from([
        (
            "profile".to_owned(),
            "You are a careful code reviewer.".to_owned(),
        ),
        ("skill:rust".to_owned(), "Check error handling.".to_owned()),
    ]);
    let (c1, c2) = (AgentId(10), AgentId(11));
    for (agent, task) in [(c1, "inspect src/a.rs"), (c2, "inspect src/b.rs")] {
        model.grants(agent, &acts);
        model.assemble(
            agent,
            &[
                Released::Start {
                    rows: rows.clone(),
                    at: 0,
                },
                Released::Start {
                    rows: rows.clone(),
                    at: 1,
                },
                Released::Prompt {
                    text: task.to_owned(),
                },
            ],
        );
    }
    let b1: Value = serde_json::from_str(&model.body(c1)).map_err(|e| e.to_string())?;
    let b2: Value = serde_json::from_str(&model.body(c2)).map_err(|e| e.to_string())?;
    assert_eq!(b1["instructions"], b2["instructions"]);
    assert_eq!(b1["tools"], b2["tools"]);
    let i1 = b1["input"].as_array().ok_or("no input 1")?;
    let i2 = b2["input"].as_array().ok_or("no input 2")?;
    assert_eq!(i1.len(), i2.len());
    // Every item before the final task prompt is byte-identical.
    assert!(i1.len() >= 4, "{i1:?}");
    assert_eq!(i1[..i1.len() - 1], i2[..i2.len() - 1]);
    assert_ne!(i1.last(), i2.last());
    Ok(())
}
