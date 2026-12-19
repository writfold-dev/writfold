use super::*;

#[test]
fn a_filing_is_named_only_at_exactly_one_unclaimed_receipt_and_no_rival() {
    for rivals in [0u64, 1, 3] {
        assert_eq!(found(0, rivals), Named::Nothing);
        let one = if rivals == 0 {
            Named::One
        } else {
            Named::Several
        };
        assert_eq!(found(1, rivals), one);
        for many in [2, 3, u64::MAX] {
            assert_eq!(found(many, rivals), Named::Several);
        }
    }
}

#[test]
fn reconcile_needs_exactly_one_and_no_rival_and_abandon_never_files() {
    for candidates in [0u64, 1, 2, 9] {
        for rivals in [0u64, 1] {
            assert_eq!(close(Settle::Abandon, (candidates, rivals)), Closed::Failed);
            let want = if candidates == 1 && rivals == 0 {
                Closed::Filed
            } else {
                Closed::Refused
            };
            assert_eq!(close(Settle::Reconcile, (candidates, rivals)), want);
        }
    }
}

#[test]
fn the_session_continues_only_when_nothing_is_open_and_the_ledger_has_what_the_journal_returned() {
    for open in [0u64, 1, 4] {
        for present in [false, true] {
            for attempts in [0u64, 2, 5] {
                for intents in [0u64, 1, 3] {
                    for returned in [0u64, 2, 5] {
                        let got = may_continue(open, (present, attempts), (intents, returned));
                        let want = open == 0
                            && if present {
                                attempts >= returned
                            } else {
                                intents == 0
                            };
                        assert_eq!(
                            got, want,
                            "{open} {present} {attempts} {intents} {returned}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn a_repo_that_predates_the_ledger_is_clean_until_a_gate_is_called() {
    assert!(may_continue(0, (false, 0), (0, 0)));
    assert!(!may_continue(0, (false, 0), (1, 0)));
}
