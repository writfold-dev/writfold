use super::*;
use crate::policy::Pin;

fn done(id: u64) -> Step {
    Step {
        id,
        close: Close::Passed,
        gated: true,
    }
}

fn todo(id: u64) -> Step {
    Step {
        id,
        close: Close::Open,
        gated: true,
    }
}

fn bare(id: u64) -> Step {
    Step {
        id,
        close: Close::Open,
        gated: false,
    }
}

fn word(id: u64) -> Step {
    Step {
        id,
        close: Close::Passed,
        gated: false,
    }
}

fn plan(steps: Vec<Step>) -> Plan {
    Plan {
        read: true,
        run: 7,
        steps,
        facts: Facts {
            run_closed: false,
            required_present: true,
            pin: Pin::Same,
            repinned: false,
            stale: false,
        },
    }
}

fn approved() -> Snap {
    Snap {
        run: 7,
        ids: alloc::vec![1, 2, 3],
        opens: 2,
        bare: Vec::new(),
    }
}

#[test]
fn offer_and_snap_cases() {
    let s = snap(&plan(alloc::vec![done(1), todo(2), todo(3)]));
    assert_eq!(s.run, 7);
    assert_eq!(s.ids, alloc::vec![1, 2, 3]);
    assert_eq!(s.opens, 2);
    assert!(s.bare.is_empty());

    assert_eq!(
        offer(&plan(alloc::vec![done(1), todo(2), todo(3)])),
        Offer::Plan { by_host: true }
    );
    assert_eq!(offer(&plan(Vec::new())), Offer::NoPlan);
    assert_eq!(
        offer(&plan(alloc::vec![done(1), done(2)])),
        Offer::NothingOpen
    );
    assert_eq!(
        offer(&plan(alloc::vec![done(1), bare(2), bare(3)])),
        Offer::NoCheck
    );
    assert_eq!(
        offer(&plan(alloc::vec![
            Step {
                id: 1,
                close: Close::Skipped,
                gated: true,
            },
            todo(2),
        ])),
        Offer::Plan { by_host: false }
    );
    let mut repinned = plan(alloc::vec![done(1), todo(2)]);
    repinned.facts.repinned = true;
    assert_eq!(offer(&repinned), Offer::Plan { by_host: false });
    let mut closed = plan(alloc::vec![done(1), todo(2)]);
    closed.facts.run_closed = true;
    assert_eq!(offer(&closed), Offer::RunClosed);
    let mut unread = plan(alloc::vec![done(1), todo(2)]);
    unread.read = false;
    assert_eq!(offer(&unread), Offer::Unread);
    assert!(approve(4, 4));
    assert!(!approve(4, 5));
}

#[test]
fn verdict_and_reached_cases() {
    let s = approved();
    assert_eq!(
        verdict(&s, &plan(alloc::vec![done(1), todo(2), todo(3)])),
        Verdict::Owed(2)
    );
    assert_eq!(
        verdict(&s, &plan(alloc::vec![done(1), done(2), done(3)])),
        Verdict::Complete
    );
    assert!(reached(&s, &plan(alloc::vec![done(1), done(2), done(3)])));
    assert!(!reached(
        &Snap {
            run: 7,
            ids: alloc::vec![1, 2, 3],
            opens: 0,
            bare: Vec::new(),
        },
        &plan(alloc::vec![done(1), done(2), done(3)])
    ));
    assert_eq!(
        verdict(
            &s,
            &plan(alloc::vec![
                done(1),
                Step {
                    id: 2,
                    close: Close::Skipped,
                    gated: true,
                },
                done(3),
            ])
        ),
        Verdict::Exceptions
    );
    assert_eq!(
        verdict(&s, &plan(alloc::vec![done(1), done(3)])),
        Verdict::Changed
    );
    assert_eq!(
        verdict(&s, &plan(alloc::vec![done(1), done(2), done(3), word(4)])),
        Verdict::Exceptions
    );
    assert_eq!(
        verdict(&s, &plan(alloc::vec![done(1), done(2), done(3), bare(4)])),
        Verdict::Owed(4)
    );
    let named_snap = snap(&plan(alloc::vec![word(1), bare(2), todo(3)]));
    assert_eq!(named_snap.bare, alloc::vec![1, 2]);
    assert_eq!(
        verdict(&named_snap, &plan(alloc::vec![word(1), word(2), done(3)])),
        Verdict::Complete
    );
}

#[test]
fn claims_told_and_gates_fact_cases() {
    let s = approved();
    assert!(!may_claim(verdict(
        &s,
        &plan(alloc::vec![done(1), todo(2), todo(3)])
    )));
    assert!(may_claim(verdict(
        &s,
        &plan(alloc::vec![
            done(1),
            Step {
                id: 2,
                close: Close::Skipped,
                gated: true,
            },
            done(3),
        ])
    )));
    assert!(claims(None, &plan(alloc::vec![done(1), todo(2)])));

    assert_eq!(
        told(&plan(alloc::vec![done(1), todo(2), todo(3)])),
        Some(Place {
            index: 2,
            total: 3,
            step: 2,
        })
    );
    assert_eq!(told(&plan(alloc::vec![done(1), done(2)])), None);

    assert_eq!(
        gates_fact(&[
            Some(Standing::Checked(State::Satisfied)),
            Some(Standing::Checked(State::Satisfied)),
        ]),
        Fact::Met
    );
    assert_eq!(
        gates_fact(&[
            Some(Standing::Checked(State::Satisfied)),
            Some(Standing::Attested),
        ]),
        Fact::Unmet
    );
    assert_eq!(
        gates_fact(&[
            Some(Standing::Checked(State::Satisfied)),
            Some(Standing::Waived),
        ]),
        Fact::Unmet
    );
    assert_eq!(
        gates_fact(&[Some(Standing::Checked(State::Satisfied)), None]),
        Fact::Unknown
    );
    assert_eq!(gates_fact(&[]), Fact::Unknown);
}
