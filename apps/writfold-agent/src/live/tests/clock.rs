//! The engine's time goes on from the journal's after a resume (#1828).
use super::rows::{TestResult, call, said, sit, world};
use crate::live::Msg;
use writfold_harness::{event::Event, tool::Kind};

/// What the first sitting leaves as the session's time: an hour.
const LEFT_AT: u64 = 3_600_000;

fn ticks(line: &str) -> Option<u64> {
    let line: serde_json::Value = serde_json::from_str(line).ok()?;
    line["applied"]["tick"].as_u64()
}

#[test]
fn a_resumed_sessions_first_request_and_call_are_given_a_later_time() -> TestResult {
    let world = world("clock")?;
    let journal = world.at.join(".git/writfold/journal/session-s.jsonl");
    let first = sit(&world, vec![(0, vec![said("one")])])?;
    let later = Event::Tick { now_ms: LEFT_AT };
    first.live.to.send(Msg::Event(later))?;
    first.prompt("one")?;
    first.over()?;
    let before = std::fs::read_to_string(&journal)?.lines().count();
    let load = call("skill", Kind::Skill, "notes", "");
    let second = sit(&world, vec![(0, vec![load, said("two")])])?;
    second.prompt("two")?;
    second.over()?;
    let text = std::fs::read_to_string(&journal)?;
    let given: Vec<u64> = text.lines().skip(before).filter_map(ticks).collect();
    // Before the answer that asks for the call, and before what it returned.
    assert!(given.len() >= 2, "{given:?}\n{text}");
    assert!(given.iter().all(|at| *at >= LEFT_AT), "{given:?}");
    Ok(())
}
