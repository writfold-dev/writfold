use super::loopback::{ok, serve};
use super::*;
use crate::provider::redact;
use crate::provider::{Endpoint, OpenAi, Secret, Tape};
use writfold_harness::{
    id::AgentId,
    port::{Flight, Model, ModelStep},
};

fn model(base: String, tape: Tape) -> OpenAi {
    let key = Secret::new(KEY.into()).unwrap_or_else(|_| std::process::abort());
    let mut model = OpenAi::new(Endpoint::new(base, key), "test-model".into());
    model.set_tape(tape);
    model
}

fn prompt(text: &str) -> Vec<writfold_harness::event::Released> {
    vec![writfold_harness::event::Released::Prompt {
        text: text.into(),
        blocks: Vec::new(),
    }]
}

/// A file name inside a scratch directory that goes with it.
struct Scratch {
    path: std::path::PathBuf,
    _dir: writfold_runtime::testdir::Dir,
}

impl std::ops::Deref for Scratch {
    type Target = std::path::Path;

    fn deref(&self) -> &std::path::Path {
        &self.path
    }
}

impl AsRef<std::path::Path> for Scratch {
    fn as_ref(&self) -> &std::path::Path {
        &self.path
    }
}

fn file(name: &str) -> Scratch {
    let dir = writfold_runtime::testdir::Dir::new("tape").unwrap_or_else(|_| std::process::abort());
    Scratch {
        path: dir.join(name),
        _dir: dir,
    }
}

#[test]
fn a_recording_holds_no_key_and_no_environment_secret_and_replays_the_same_steps() {
    let path = file("a.jsonl");
    let (base, _) = serve(vec![ok(TEXT)]);
    let tape = Tape::record(&path).unwrap_or_else(|_| std::process::abort());
    let live = model(base, tape).next(AgentId::MAIN, &prompt(&format!("my key is {KEY}")));
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    assert_eq!(text.lines().count(), 1);
    assert!(!text.contains(KEY), "{text}");
    assert!(!text.contains("SECRETKEY"), "{text}");
    assert!(!text.to_lowercase().contains("authorization"));
    // A replay needs no key and no server.
    let replay = Tape::replay(&path).unwrap_or_else(|_| std::process::abort());
    let mut again = OpenAi::from_env(Some("test-model".into()), replay)
        .unwrap_or_else(|_| std::process::abort());
    let steps = again.next(AgentId::MAIN, &prompt(&format!("my key is {KEY}")));
    assert_eq!(steps, live);
    assert!(steps.contains(&ModelStep::Done));
}

#[test]
fn an_exchange_is_served_once_and_an_empty_tape_fails_the_step() {
    let path = file("b.jsonl");
    let (base, _) = serve(vec![ok(TEXT)]);
    let tape = Tape::record(&path).unwrap_or_else(|_| std::process::abort());
    model(base, tape).next(AgentId::MAIN, &prompt("hi"));
    let replay = Tape::replay(&path).unwrap_or_else(|_| std::process::abort());
    let mut again = OpenAi::from_env(Some("test-model".into()), replay)
        .unwrap_or_else(|_| std::process::abort());
    again.next(AgentId::MAIN, &prompt("hi"));
    let second = again.next(AgentId::MAIN, &prompt("again"));
    assert!(
        matches!(second.last(), Some(ModelStep::Failed(_))),
        "{second:?}"
    );
}

#[test]
fn a_recording_is_never_overwritten() {
    let path = file("c.jsonl");
    let _ = std::fs::write(&path, "keep");
    assert!(Tape::record(&path).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap_or_default(), "keep");
}

#[test]
fn redaction_takes_out_the_key_a_bearer_token_and_environment_values() {
    let key = Secret::new(KEY.into()).unwrap_or_else(|_| std::process::abort());
    let said = redact(
        &format!("Authorization: Bearer abc123 {KEY} sk-other"),
        Some(&key),
    );
    assert!(!said.contains("abc123") && !said.contains("SECRETKEY") && !said.contains("sk-other"));
    if let Some(path) = std::env::var("PATH").ok().filter(|p| p.len() >= 6) {
        assert!(!redact(&format!("p={path}"), None).contains(&path));
    }
}

#[test]
fn a_replay_of_a_missing_or_broken_file_says_so() {
    assert!(Tape::replay(&file("none.jsonl")).is_err());
    let path = file("d.jsonl");
    let _ = std::fs::write(&path, "not json\n");
    assert!(Tape::replay(&path).is_err());
}

#[test]
fn a_changed_request_fails_strict_replay_naming_the_field_and_passes_lenient() {
    let path = file("e.jsonl");
    let (base, _) = serve(vec![ok(TEXT)]);
    let tape = Tape::record(&path).unwrap_or_else(|_| std::process::abort());
    model(base, tape).next(AgentId::MAIN, &prompt("hi"));
    let strict = Tape::replay(&path).unwrap_or_else(|_| std::process::abort());
    let mut again = OpenAi::from_env(Some("test-model".into()), strict)
        .unwrap_or_else(|_| std::process::abort());
    let steps = again.next(AgentId::MAIN, &prompt("a different prompt"));
    let Some(ModelStep::Failed(why)) = steps.last() else {
        std::process::abort()
    };
    assert!(why.contains("differs from the recording"), "{why}");
    assert!(why.contains("`input[0].content"), "{why}");
    let lenient = Tape::replay(&path)
        .unwrap_or_else(|_| std::process::abort())
        .lenient();
    let mut again = OpenAi::from_env(Some("test-model".into()), lenient)
        .unwrap_or_else(|_| std::process::abort());
    let steps = again.next(AgentId::MAIN, &prompt("a different prompt"));
    assert!(steps.contains(&ModelStep::Done), "{steps:?}");
}

#[test]
fn a_flight_withdrawn_before_execution_never_reaches_the_tape_or_wire()
-> Result<(), Box<dyn std::error::Error>> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let path = file("withdrawn.jsonl");
    let base = format!("http://{}", listener.local_addr()?);
    let mut adapter = model(base, Tape::record(&path)?);
    let Flight::Away(job) = adapter.start(AgentId::MAIN, &prompt("withdrawn")) else {
        return Err("expected a scheduled request".into());
    };
    adapter.withdraw(AgentId::MAIN);
    job();
    assert_eq!(
        std::fs::metadata(&path)?.len(),
        0,
        "even a failed post is recorded"
    );
    assert!(
        listener
            .accept()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::WouldBlock)
    );
    Ok(())
}

#[test]
fn the_bytes_the_site_saw_are_the_bytes_on_the_wire_and_a_held_request_sends_nothing() {
    let (base, seen) = serve(vec![ok(TEXT)]);
    let mut adapter = model(base, Tape::Off);
    let saw = adapter
        .assemble(AgentId::MAIN, &prompt("hello"))
        .unwrap_or_default();
    let steps = adapter.next(AgentId::MAIN, &prompt("hello"));
    assert!(steps.contains(&ModelStep::Done), "{steps:?}");
    let wire = seen.lock().map(|l| l.clone()).unwrap_or_default();
    assert_eq!(wire.len(), 1);
    assert!(
        wire[0].ends_with(&saw),
        "the request body is the assembled one"
    );
    assert_eq!(saw.matches("hello").count(), 1, "released once, not twice");

    let (base, seen) = serve(vec![ok(TEXT)]);
    let mut adapter = model(base, Tape::Off);
    adapter.assemble(AgentId::MAIN, &prompt("held"));
    adapter.forget(AgentId::MAIN);
    assert!(seen.lock().map(|l| l.is_empty()).unwrap_or(false));
}
