//! In `open` a held call refuses nothing, and every other rule judges the
//! call as ever (#1542): the project's own no stands, and what holds is
//! said only when a call goes on, once for each thing.
use super::*;
use writfold_harness::event::View;

/// Two attempts of this session that nothing closed, whose calls no
/// journal says still run, and in the second's ledger a line cut short.
fn held(at: &Path) -> TestResult {
    let dir = at.join(".git/writfold/attempts");
    std::fs::create_dir_all(&dir)?;
    let open = serde_json::json!({"attempt": "a-1", "gate": "unit", "repo": "r", "pid": 1,
        "by": "s1:1", "receipt": "runs/r1/gates/a-1.json"});
    std::fs::write(dir.join("r1.jsonl"), format!("{open}\n"))?;
    let other = serde_json::json!({"attempt": "b-1", "gate": "quick", "repo": "r", "pid": 1,
        "by": "s1:2", "receipt": "runs/r2/gates/b-1.json"});
    std::fs::write(
        dir.join("r2.jsonl"),
        format!("{other}\n{{\"closed\":\"b-1\",\"rec"),
    )?;
    Ok(())
}

fn said(policy: &CorePolicy) -> Vec<String> {
    (policy.attempts.shown.iter())
        .filter_map(|view| match view {
            View::Notice { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn in_open_a_rules_no_stands_over_a_held_call_and_what_holds_is_said_when_a_call_goes_on()
-> TestResult {
    let (_dir, at) = kb("held-open")?;
    held(&at)?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    // The rule `no-push` refuses this one; nothing refuses the edit.
    let gate = call(1, "kb", Kind::Kb, "gate run unit");
    let edit = call(2, "edit", Kind::Write, "notes.txt");
    // Not in open, attempts refuse both before any rule is asked.
    for call in [&gate, &edit] {
        let refused = ask(&mut policy, Site::PreTool, call);
        assert_eq!(refused.decision, Decision::Deny);
        assert!(
            refused.reason.contains("attempts do not reconcile"),
            "{}",
            refused.reason
        );
    }
    policy.attempts.open = true;
    // In open the rule is asked, and its no is the answer: nothing is said
    // of what holds, since the call did not go on.
    let no = ask(&mut policy, Site::PreTool, &gate);
    assert_eq!(no.decision, Decision::Deny);
    assert!(
        !no.reason.contains("attempts do not reconcile") && no.reason.contains("no-push"),
        "{}",
        no.reason
    );
    assert_eq!(said(&policy), Vec::<String>::new());
    // A call that goes on: each thing that holds is said, once.
    assert_eq!(
        ask(&mut policy, Site::PreTool, &edit).decision,
        Decision::Pass
    );
    let once = said(&policy);
    let [first, second, lines] = once.as_slice() else {
        return Err(format!("{once:?}").into());
    };
    assert!(
        first.starts_with("call 1 (gate unit) was cut off")
            && second.starts_with("call 2 (gate quick) was cut off")
            && lines.contains("cannot be read"),
        "{once:?}"
    );
    assert_eq!(
        ask(&mut policy, Site::PreTool, &edit).decision,
        Decision::Pass
    );
    assert_eq!(said(&policy), once);
    // The rule's no stands after it too.
    assert_eq!(
        ask(&mut policy, Site::PreTool, &gate).decision,
        Decision::Deny
    );
    Ok(())
}
