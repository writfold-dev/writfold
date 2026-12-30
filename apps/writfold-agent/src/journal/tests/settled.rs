//! What a resume reconciled is read back (#1539), and what the operator
//! abandoned (#1542): the line ends that call's uncertainty, and no other's.
use super::*;

/// The intent of a `kb` call, as a session journals it.
fn kb_intent(journal: &mut FileJournal, id: u64, subject: &str) -> TestResult {
    let call = Call {
        net: false,
        shows: Vec::new(),
        commit: None,
        id: CallId(id),
        agent: AgentId::MAIN,
        tool: "kb".into(),
        kind: Kind::Kb,
        subject: subject.into(),
        args: String::new(),
    };
    journal.intent(&call, &writfold_harness::tool::Allowed::host(Vec::new()))
}

#[test]
fn a_reconciled_line_ends_that_calls_uncertainty_and_no_others() -> TestResult {
    let (_dir, at) = scratch("settled")?;
    let mut journal = opened(&at)?.0;
    for id in [3, 4, 5] {
        kb_intent(&mut journal, id, "gate run quick")?;
    }
    kb_intent(&mut journal, 6, "checkpoint write")?;
    // A journal from before such lines were read: as it always was.
    let before = read(&at)?.ok_or("no journal")?;
    let cut = [CallId(3), CallId(4), CallId(5), CallId(6)];
    assert_eq!(before.uncertain(), cut);
    assert!(before.settled().is_empty() && before.reconciled.is_empty());
    // A resume settled call 4, and said so twice, as an older reader did.
    append_reconciled(&at, CallId(4), "runs/r/gates/quick-1.json")?;
    append_reconciled(&at, CallId(4), "runs/r/gates/quick-2.json")?;
    // A line for a call that has no intent here, or whose intent is no gate
    // run, settles nothing: only a gate run is ever reconciled.
    append_reconciled(&at, CallId(9), "runs/r/gates/quick-3.json")?;
    append_reconciled(&at, CallId(6), "runs/r/gates/quick-4.json")?;
    let after = read(&at)?.ok_or("no journal")?;
    assert_eq!(after.uncertain(), [CallId(3), CallId(5), CallId(6)]);
    assert_eq!(after.reconciled.len(), 4);
    // What the first reconciliation found is what is read.
    assert_eq!(
        after.settled(),
        [(CallId(4), "runs/r/gates/quick-1.json".to_owned())]
    );
    Ok(())
}

#[test]
fn an_abandoned_line_ends_that_calls_uncertainty_and_no_others() -> TestResult {
    let (_dir, at) = scratch("abandoned")?;
    let mut journal = opened(&at)?.0;
    for id in [3, 4, 5] {
        kb_intent(&mut journal, id, "gate run quick")?;
    }
    kb_intent(&mut journal, 6, "checkpoint write")?;
    append_abandoned(&at, CallId(4))?;
    // Said twice, for a call with no intent, and for one that is no gate
    // run: only a gate run has an attempt to abandon.
    append_abandoned(&at, CallId(4))?;
    append_abandoned(&at, CallId(9))?;
    append_abandoned(&at, CallId(6))?;
    let text = std::fs::read_to_string(&at).unwrap_or_default();
    assert!(
        text.contains("{\"abandoned\":{\"call\":4},\"seq\":5}\n"),
        "{text}"
    );
    let after = read(&at)?.ok_or("no journal")?;
    assert_eq!(after.given_up(), [CallId(4)]);
    assert_eq!(after.uncertain(), [CallId(3), CallId(5), CallId(6)]);
    assert!(after.settled().is_empty());
    // A call that was reconciled to a receipt is not abandoned.
    append_reconciled(&at, CallId(4), "runs/r/gates/quick-1.json")?;
    let after = read(&at)?.ok_or("no journal")?;
    assert!(after.given_up().is_empty());
    assert_eq!(after.settled().len(), 1);
    assert_eq!(after.uncertain(), [CallId(3), CallId(5), CallId(6)]);
    Ok(())
}
