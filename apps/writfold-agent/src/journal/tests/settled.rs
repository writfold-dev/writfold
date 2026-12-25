//! What a resume reconciled is read back (#1539): the line ends that call's
//! uncertainty, and no other's.
use super::*;

/// The intent of a gate call, as a session journals it.
fn gate_intent(journal: &mut FileJournal, id: u64) -> TestResult {
    let call = Call {
        net: false,
        shows: Vec::new(),
        commit: None,
        id: CallId(id),
        agent: AgentId::MAIN,
        tool: "kb".into(),
        kind: Kind::Kb,
        subject: "gate run quick".into(),
        args: String::new(),
    };
    journal.intent(&call, &writfold_harness::tool::Allowed::host(Vec::new()))
}

#[test]
fn a_reconciled_line_ends_that_calls_uncertainty_and_no_others() -> TestResult {
    let (_dir, at) = scratch("settled")?;
    let mut journal = opened(&at)?.0;
    for id in [3, 4, 5] {
        gate_intent(&mut journal, id)?;
    }
    // A journal from before such lines were read: as it always was.
    let before = read(&at)?.ok_or("no journal")?;
    assert_eq!(before.uncertain(), [CallId(3), CallId(4), CallId(5)]);
    assert!(before.settled().is_empty() && before.reconciled.is_empty());
    // A resume settled call 4, and said so twice, as an older reader did.
    append_reconciled(&at, CallId(4), "runs/r/gates/quick-1.json")?;
    append_reconciled(&at, CallId(4), "runs/r/gates/quick-2.json")?;
    // A line for a call that has no intent here settles nothing.
    append_reconciled(&at, CallId(9), "runs/r/gates/quick-3.json")?;
    let after = read(&at)?.ok_or("no journal")?;
    assert_eq!(after.uncertain(), [CallId(3), CallId(5)]);
    assert_eq!(after.reconciled.len(), 3);
    // What the first reconciliation found is what is read.
    assert_eq!(
        after.settled(),
        [(CallId(4), "runs/r/gates/quick-1.json".to_owned())]
    );
    Ok(())
}
