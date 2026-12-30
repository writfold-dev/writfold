//! `/settle` (#1555): one box at a time for what holds the session and for
//! the calls nobody knows the end of, the oldest first.
use super::*;
use writfold_harness::event::{Event, View};

fn asked(policy: &CorePolicy, unsure: &[(u64, &str)]) -> String {
    let unsure: Vec<_> = (unsure.iter())
        .map(|(call, head)| (CallId(*call), (*head).to_owned()))
        .collect();
    match policy.settle_asked(&unsure) {
        Event::WayOut { question } => {
            assert_eq!(question.flaw(), None, "{question:?}");
            question.text
        }
        Event::Settled { text } => text,
        other => format!("{other:?}"),
    }
}

#[test]
fn the_oldest_is_asked_first_and_an_attempts_own_call_by_its_attempt() -> TestResult {
    let (_dir, at) = kb("settle")?;
    let policy = CorePolicy::open(&at, &at, "s1", None)?;
    assert_eq!(
        asked(&policy, &[]),
        "nothing holds the session, and no call is uncertain"
    );
    let one = asked(&policy, &[(7, "run sleep 9\nrm x"), (3, "edit a")]);
    assert!(
        one.starts_with("uncertain call #3: edit a was cut off"),
        "{one}"
    );
    // An attempt of call 4 holds: an older uncertain call goes before it,
    // and its own call and a newer one wait behind it.
    let dir = at.join(".git/writfold/attempts");
    std::fs::create_dir_all(&dir)?;
    let open = serde_json::json!({"attempt": "a-1", "gate": "unit", "repo": "r", "pid": 1,
        "by": "s1:4", "receipt": "runs/r1/gates/a-1.json"});
    std::fs::write(dir.join("r1.jsonl"), format!("{open}\n"))?;
    let older = asked(&policy, &[(4, "kb gate run unit"), (2, "edit b")]);
    assert!(older.starts_with("uncertain call #2: "), "{older}");
    for unsure in [&[(4, "kb gate run unit"), (9, "edit c")][..], &[]] {
        let held = asked(&policy, unsure);
        assert!(held.starts_with("attempts do not reconcile"), "{held}");
    }
    Ok(())
}

#[test]
fn a_cleared_call_is_told_to_the_journal_with_who_answered() -> TestResult {
    let (_dir, at) = kb("settle-clear")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let journal = crate::journal::path(&at.join(".git"), "s1");
    std::fs::create_dir_all(journal.parent().ok_or("no folder")?)?;
    std::fs::write(&journal, "")?;
    let about = asked(&policy, &[(3, "edit a")]);
    let kept = policy.attempts_settle(&about, "leave it open");
    assert_eq!(kept, "call 3 stays uncertain");
    assert_eq!(std::fs::read_to_string(&journal)?, "");
    let done = policy.attempts_settle(&about, "clear it");
    assert_eq!(done, "call 3 cleared; nothing was run");
    assert_eq!(policy.attempts.shown, [View::Cleared(CallId(3))]);
    let written = std::fs::read_to_string(&journal)?;
    let line: serde_json::Value = serde_json::from_str(&written)?;
    assert_eq!(
        line["cleared"],
        serde_json::json!({"call": 3, "by": "operator"})
    );
    assert_eq!(line["seq"], serde_json::json!(1));
    let read = crate::journal::read(&journal)?.ok_or("no journal")?;
    assert_eq!(read.cleared, [CallId(3)]);
    Ok(())
}
