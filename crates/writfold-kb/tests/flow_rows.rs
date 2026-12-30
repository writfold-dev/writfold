//! Flow rows (#721, RFC 2026-12-19-flows): `.writfold/flows/<id>.toml`
//! rows compile to guard rules judged beside the hand-written ones, under
//! the id `<flow>.<row>`; a row that owes nothing, names actors before a
//! call, audits without an end or says a key no row has is refused by
//! `kb lint`.
mod support;

use serde_json::{Value, json};
use support::{NOW, TestResult, World, indexed, world};
use writfold_kb::hook::{HookEnv, run};

const FLOW: &str = "schema = \"writfold-flow/1\"\nid = \"change\"\ntitle = \"A change\"\n\n[[before]]\nid = \"push\"\ncommands = [\"git push\"]\nrequire = [\"run.current\"]\nsay = \"Nothing is pushed without a run.\"\n\n[[stop]]\nid = \"settle\"\nrequire = [\"saw:shell:cargo test\"]\nlimit = 1\n";

fn put(w: &World, text: &str) -> TestResult {
    let path = w.kb.join(".writfold/flows/change.toml");
    std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
    std::fs::write(path, text)?;
    Ok(())
}

fn fire(w: &World, event: &str, extra: Value) -> Value {
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    };
    let mut e = json!({"session_id": "s1", "cwd": w.code.display().to_string(),
        "last_assistant_message": "done"});
    for (k, v) in extra.as_object().into_iter().flatten() {
        e[k] = v.clone();
    }
    let out = run(event, &e.to_string(), &env);
    serde_json::from_str(&out.stdout).unwrap_or(Value::Null)
}

fn lint(w: &World) -> TestResult<String> {
    let mut request = w.request(writfold_kb::Verb::Lint {
        paths: Vec::new(),
        repo: None,
        records: false,
        deny_warnings: false,
        rename: None,
    });
    request.json = true;
    Ok(writfold_kb::run(&request)?.text)
}

#[test]
fn a_before_row_refuses_under_its_flows_id_and_a_stop_row_blocks() -> TestResult {
    let w = world(&[])?;
    put(&w, FLOW)?;
    let out = fire(
        &w,
        "pre-tool-use",
        json!({"tool_name": "Bash", "tool_input": {"command": "git push"}}),
    );
    let decision = &out["hookSpecificOutput"];
    assert_eq!(decision["permissionDecision"], "deny", "{out}");
    let why = decision["permissionDecisionReason"].as_str().unwrap_or("");
    assert!(why.contains("change.push"), "{why}");
    assert!(why.contains("Nothing is pushed without a run."), "{why}");
    let stop = fire(&w, "stop", json!({"stop_hook_active": false}));
    assert_eq!(stop["decision"], "block", "{stop}");
    assert!(
        stop["reason"]
            .as_str()
            .is_some_and(|r| r.contains("change.settle")),
        "{stop}"
    );
    Ok(())
}

#[test]
fn a_clean_flow_lints_clean_and_each_refusal_is_reported() -> TestResult {
    let w = world(&[])?;
    put(&w, FLOW)?;
    let clean = lint(&w)?;
    assert!(!clean.contains("flow."), "{clean}");
    let bad = |text: &str, code: &str| -> TestResult {
        put(&w, text)?;
        let said = lint(&w)?;
        assert!(said.contains(code), "{code}: {said}");
        Ok(())
    };
    let head = "schema = \"writfold-flow/1\"\nid = \"change\"\n\n";
    bad(
        &format!("{head}[[before]]\nid = \"a\"\ncommands = [\"git push\"]\n"),
        "flow.row-empty",
    )?;
    bad(
        &format!(
            "{head}[[before]]\nid = \"a\"\ncommands = [\"git push\"]\nrequire = [\"run.current\"]\nagents = [\"x\"]\n"
        ),
        "flow.row-agents",
    )?;
    bad(
        &format!(
            "{head}[[before]]\nid = \"a\"\ncommands = [\"git push\"]\nrequire = [\"run.current\"]\nmode = \"audit\"\n"
        ),
        "flow.row-audit",
    )?;
    bad(
        &format!(
            "{head}[[before]]\nid = \"a\"\ncommands = [\"git push\"]\nrequire = [\"run.current\"]\n[[stop]]\nid = \"a\"\nrequire = [\"run.current\"]\n"
        ),
        "flow.row-twice",
    )?;
    bad(
        &format!(
            "{head}[[before]]\nid = \"a\"\ncommands = [\"git push\"]\nrequire = [\"run.current\"]\nwarn = true\n"
        ),
        "not a flow row key",
    )?;
    bad(&format!("{head}[other]\nx = 1\n"), "not a flow table")?;
    Ok(())
}

fn policy(w: &World) -> TestResult<String> {
    Ok(
        writfold_kb::run(&w.request(writfold_kb::Verb::Policy(writfold_kb::PolicyVerb::Show)))?
            .text,
    )
}

fn identity(text: &str) -> String {
    let at = text.find("identity=").map_or(0, |i| i + 9);
    text[at..]
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_owned()
}

#[test]
fn a_flow_file_is_counted_and_moves_the_policy_identity() -> TestResult {
    let w = world(&["research-policy"])?;
    let plain = policy(&w)?;
    assert!(!plain.contains("flows="), "{plain}");
    put(&w, FLOW)?;
    let with = policy(&w)?;
    assert_ne!(identity(&plain), identity(&with), "{with}");
    assert!(with.contains("flows=1"), "{with}");
    put(&w, &FLOW.replace("limit = 1", "limit = 2"))?;
    assert_ne!(identity(&with), identity(&policy(&w)?));
    Ok(())
}

#[test]
fn a_required_flow_that_does_not_load_is_undefined_and_one_that_does_is_met() -> TestResult {
    let w = world(&[])?;
    let site = w.kb.join(".writfold/guards.toml");
    std::fs::create_dir_all(site.parent().ok_or("parent")?)?;
    std::fs::write(
        &site,
        "schema = \"writfold-guard-site/1\"\nrequired = [\"flow:change\"]\n",
    )?;
    assert!(lint(&w)?.contains("ref.undefined"));
    put(&w, FLOW)?;
    assert!(!lint(&w)?.contains("ref.undefined"), "{}", lint(&w)?);
    Ok(())
}

fn show(w: &World) -> TestResult<String> {
    let ws = writfold_kb::workspace::discover(Some(&w.kb), &w.code)?;
    Ok(writfold_kb::guard::flow_text::show(&ws, &w.code, None))
}

#[test]
fn the_generated_text_names_the_effect_what_it_owes_and_the_say_and_is_stable() -> TestResult {
    let w = world(&[])?;
    put(&w, FLOW)?;
    let text = show(&w)?;
    assert!(text.starts_with("flow change: A change\n"), "{text}");
    assert!(
        text.contains("- before git push: a current run. Nothing is pushed without a run."),
        "{text}"
    );
    assert!(
        text.contains("- at the end of a turn: a shell call matching `cargo test`"),
        "{text}"
    );
    assert_eq!(text, show(&w)?, "the same files give the same bytes");
    Ok(())
}

#[test]
fn check_compares_the_marked_block_and_lint_warns_when_it_differs() -> TestResult {
    let w = world(&[])?;
    put(&w, FLOW)?;
    let text = show(&w)?;
    let file = w.kb.join("AGENTS.md");
    let marked = |body: &str| {
        format!(
            "# Notes\n\n{}\n{body}\n{}\n",
            writfold_kb::guard::flow_text::BEGIN,
            writfold_kb::guard::flow_text::END
        )
    };
    std::fs::write(&file, marked(text.trim_end()))?;
    let args = writfold_kb::guard::flow_verb::Args {
        check: Some(file.clone()),
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        ..Default::default()
    };
    assert_eq!(writfold_kb::guard::flow_verb::run(&args).exit, 0);
    assert!(!lint(&w)?.contains("flow.text-differs"));
    std::fs::write(&file, marked("stale words"))?;
    let said = writfold_kb::guard::flow_verb::run(&args);
    assert_eq!(said.exit, 2, "{said:?}");
    assert!(lint(&w)?.contains("flow.text-differs"));
    std::fs::write(&file, "no block here\n")?;
    assert_eq!(writfold_kb::guard::flow_verb::run(&args).exit, 1);
    Ok(())
}

#[test]
fn the_start_packet_and_a_childs_start_carry_the_flow_text() -> TestResult {
    let w = world(&[])?;
    indexed(&w)?;
    put(&w, FLOW)?;
    let start = fire(
        &w,
        "session-start",
        json!({"source": "startup", "hook_event_name": "SessionStart"}),
    );
    let context = start["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap_or("");
    assert!(context.contains("flow change: A change"), "{context}");
    let child = fire(
        &w,
        "subagent-start",
        json!({"agent_id": "a", "agent_type": "worker"}),
    );
    let text = child["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap_or("");
    assert!(text.contains("flow change: A change"), "{text}");
    Ok(())
}

#[test]
fn a_hand_written_rule_that_restates_a_row_is_warned() -> TestResult {
    let w = world(&[])?;
    put(&w, FLOW)?;
    let rule = w.kb.join(".writfold/guards/push.toml");
    std::fs::create_dir_all(rule.parent().ok_or("parent")?)?;
    std::fs::write(
        &rule,
        "schema = \"writfold-guard-rule/1\"\nid = \"push\"\nevent = \"pre-tool-use\"\ncommands = [\"git push\"]\nrequire = [\"run.current\"]\naction = \"deny\"\n",
    )?;
    assert!(lint(&w)?.contains("flow.restated"));
    std::fs::write(
        &rule,
        std::fs::read_to_string(&rule)?.replace("run.current", "gates.met"),
    )?;
    assert!(!lint(&w)?.contains("flow.restated"));
    Ok(())
}

#[test]
fn a_flow_row_names_what_it_requires_and_is_listed_by_policy_use() -> TestResult {
    let w = world(&[])?;
    let gate = w.kb.join(".writfold/gates/unit.toml");
    std::fs::create_dir_all(gate.parent().ok_or("parent")?)?;
    std::fs::write(
        &gate,
        "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"cargo\", \"test\"]\ntimeout_seconds = 600\nscope = [\"src/**\"]\n",
    )?;
    let named = FLOW.replace("require = [\"run.current\"]", "require = [\"gate:unit\"]");
    put(&w, &named)?;
    let said = lint(&w)?;
    assert!(
        !said.contains("def.unreferenced"),
        "a row names the gate: {said}"
    );
    let used =
        writfold_kb::run(&w.request(writfold_kb::Verb::Policy(writfold_kb::PolicyVerb::Use)))?.text;
    assert!(used.contains("change.push"), "{used}");
    Ok(())
}

#[test]
fn flows_alone_are_read_once_where_the_kb_root_is_the_repository_in_view() -> TestResult {
    let w = world(&[])?;
    indexed(&w)?;
    let guards = w.kb.join(".writfold/guards");
    assert!(!guards.exists(), "the fixture has flows only");
    put(&w, FLOW)?;
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.kb.clone(),
        now: Some(NOW + 3600),
    };
    let probe = json!({"session_id": "s1", "cwd": w.kb.display().to_string(),
        "tool_name": "Bash", "tool_input": {"command": "git push"}});
    let out = run("pre-tool-use", &probe.to_string(), &env);
    let out: Value = serde_json::from_str(&out.stdout)?;
    let why = out["hookSpecificOutput"]["permissionDecisionReason"]
        .as_str()
        .unwrap_or_default();
    assert!(why.contains("change.push"), "{out}");
    assert!(!why.contains("defined twice"), "{why}");
    let probe =
        json!({"writfold_probe": true, "session_id": "s1", "cwd": w.kb.display().to_string()});
    let answer = run("session-start", &probe.to_string(), &env).stdout;
    assert!(answer.contains("rules=2 problems=0"), "{answer}");
    Ok(())
}

const KEYS: &str = "schema = \"writfold-flow/1\"\nid = \"change\"\n\n\
[[before]]\nid = \"force\"\ncommands = [\"git push\"]\ncommand_has = [\"--force\", \"-f\"]\nrequire = [\"never\"]\n\n\
[[before]]\nid = \"draft\"\ncommands = [\"gh pr create\"]\ncommand_lacks = [\"--draft\"]\nrequire = [\"never\"]\n\n\
[[before]]\nid = \"repos\"\nkinds = [\"write\"]\nrepos = [\"demo-*\", \"!demo-scratch\"]\nrequire = [\"run.current\"]\n\n\
[[before]]\nid = \"paths\"\ntools = [\"Edit\"]\npaths = [\"src/**\", \"!src/gen/**\"]\nrequire = [\"run.current\"]\n\n\
[[before]]\nid = \"seen\"\ncommands = [\"git commit\"]\nrequire = [\"saw:shell:cargo test\"]\nsaw_since = \"session\"\nsaw_by = \"session\"\n\n\
[[stop]]\nid = \"workers\"\nagents = [\"worker\", \"!reviewer\"]\nrequire = [\"run.current\"]\nlimit = 1\n\n\
[[stop]]\nid = \"scoped\"\nkinds = [\"write\"]\nrepos = [\"demo-*\"]\nagents = [\"worker\"]\nrequire = [\"run.current\"]\nlimit = 1\n\n\
[[stop]]\nid = \"pushed\"\ncommands = [\"git push\"]\ncommand_has = [\"--force\"]\nrequire = [\"run.current\"]\nlimit = 1\n";

#[test]
fn flow_show_says_every_scope_key_a_row_carries() -> TestResult {
    let w = world(&[])?;
    put(&w, KEYS)?;
    let text = show(&w)?.replace("\n  ", " ");
    for want in [
        "- before git push with --force or -f: nothing: it is always refused.",
        "- before gh pr create unless it has --draft: nothing: it is always refused.",
        "- before a write in demo-*, not demo-scratch: a current run.",
        "- before Edit; a call to src/**, not src/gen/**: a current run.",
        "- before git commit: a shell call matching `cargo test` (seen by anyone in the session, in the whole session, not only since the context was last cut).",
        "- at the end of a turn of worker, not reviewer: a current run.",
        "- at the end of a turn of worker that wrote in demo-*: a current run.",
        "- at the end of a turn that made git push with --force: a current run.",
    ] {
        assert!(text.contains(want), "{want}\n{text}");
    }
    Ok(())
}
