//! The self-test at session start (#746, RFC 2026-12-19-site-census): run
//! once when the registrations file or the binary changed since the last
//! whole pass, say one line when it is not whole, mark the result for the
//! census, and do nothing when nothing changed.
mod support;

use serde_json::{Value, json};
use support::{NOW, TestResult, World, indexed, world};
use writfold_kb::hook::{EVENTS, HookEnv, run};

const SKILL: &str = "schema = \"writfold-guard-rule/1\"\nid = \"skills\"\nevent = \"pre-tool-use\"\ntools = [\"Skill\"]\nrequire = [\"run.current\"]\naction = \"deny\"\n";

fn camel(event: &str) -> String {
    event
        .split('-')
        .map(|p| p[..1].to_uppercase() + &p[1..])
        .collect()
}

/// A registrations file whose commands answer the probe as writfold does,
/// without the binary; `skip` leaves one site out.
fn registrations(w: &World, skip: Option<&str>) -> TestResult {
    let mut hooks = serde_json::Map::new();
    for event in EVENTS {
        if skip == Some(event) {
            continue;
        }
        let answer = format!(
            "printf '%s\\n' 'writfold-probe/1 site={event} version=0 posture=open rules=1 problems=0'"
        );
        hooks.insert(
            camel(event),
            json!([{"hooks": [{"type": "command", "command": answer, "timeout": 5}]}]),
        );
    }
    let file = w.code.join("plugins/writfold/hooks/hooks.json");
    std::fs::create_dir_all(file.parent().ok_or("parent")?)?;
    std::fs::write(file, json!({"hooks": hooks}).to_string())?;
    Ok(())
}

fn ruled() -> TestResult<World> {
    let w = world(&[])?;
    let rule = w.kb.join(".writfold/guards/skills.toml");
    std::fs::create_dir_all(rule.parent().ok_or("parent")?)?;
    std::fs::write(rule, SKILL)?;
    registrations(&w, None)?;
    indexed(&w)?;
    Ok(w)
}

fn start(w: &World, session: &str) -> Value {
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(NOW + 3600),
    };
    let e = json!({"session_id": session, "cwd": w.code.display().to_string(),
        "hook_event_name": "SessionStart", "source": "startup"});
    let out = run("session-start", &e.to_string(), &env);
    serde_json::from_str(&out.stdout).unwrap_or(Value::Null)
}

fn marks(w: &World, session: &str) -> String {
    std::fs::read_to_string(w.kb.join(format!(".git/writfold/seen/{session}.seen")))
        .unwrap_or_default()
}

fn stamp(w: &World) -> std::path::PathBuf {
    w.kb.join(".git/writfold/selftest.stamp")
}

#[test]
fn nothing_changed_runs_nothing_and_prints_nothing() -> TestResult {
    let w = ruled()?;
    let first = start(&w, "s1");
    assert!(first["systemMessage"].is_null(), "{first}");
    assert!(
        marks(&w, "s1").contains("site selftest whole"),
        "{}",
        marks(&w, "s1")
    );
    assert!(stamp(&w).is_file());
    let second = start(&w, "s2");
    assert!(second["systemMessage"].is_null(), "{second}");
    assert!(!marks(&w, "s2").contains("selftest"), "{}", marks(&w, "s2"));
    Ok(())
}

#[test]
fn a_registration_removed_between_two_sessions_is_said_once_and_is_a_hole() -> TestResult {
    let w = ruled()?;
    start(&w, "s1");
    registrations(&w, Some("stop"))?;
    let second = start(&w, "s2");
    let said = second["systemMessage"].as_str().ok_or("no line")?;
    assert!(
        said.contains("not whole") && said.contains("stop"),
        "{said}"
    );
    assert!(said.contains("next: "), "{said}");
    assert!(marks(&w, "s2").contains("site selftest unwhole"));
    let session = writfold_kb::guard::census::read("s2", &marks(&w, "s2"));
    assert!(
        session.holes.iter().any(|h| h.contains("selftest")),
        "{:?}",
        session.holes
    );
    // Still not whole: asked again at the next start.
    assert!(start(&w, "s3")["systemMessage"].is_string());
    Ok(())
}

#[test]
fn a_replaced_binary_runs_the_selftest_again() -> TestResult {
    let w = ruled()?;
    start(&w, "s1");
    let old = std::fs::read_to_string(stamp(&w))?;
    let replaced: String = old
        .lines()
        .map(|l| match l.starts_with("binary ") {
            true => "binary 0.0.1:1:1".to_owned(),
            false => l.to_owned(),
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    std::fs::write(stamp(&w), replaced)?;
    start(&w, "s2");
    assert!(
        marks(&w, "s2").contains("site selftest whole"),
        "{}",
        marks(&w, "s2")
    );
    assert_eq!(std::fs::read_to_string(stamp(&w))?, old);
    Ok(())
}
