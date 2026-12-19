use super::*;

const HOLDERS: [Holder; 3] = [Holder::Parent, Holder::Free, Holder::Other];
const BOOLS: [bool; 2] = [false, true];

#[test]
fn a_second_writer_to_the_shared_tree_is_never_admitted() {
    for ask in BOOLS {
        for may in BOOLS {
            for holder in HOLDERS {
                let got = admit(ask, may, false, holder);
                if got == Admit::Lend {
                    assert!(ask && may && holder != Holder::Other);
                }
                if holder == Holder::Other && ask {
                    assert_ne!(got, Admit::Lend);
                }
            }
        }
    }
}

#[test]
fn a_tree_of_its_own_is_granted_only_to_a_parent_that_may_write() {
    for holder in HOLDERS {
        assert_eq!(admit(true, true, true, holder), Admit::Own);
        assert_eq!(admit(true, false, true, holder), Admit::Refuse);
        assert_eq!(admit(false, true, true, holder), Admit::NoWrite);
    }
}

#[test]
fn tree_numbers_only_rise() {
    assert_eq!(fresh(0), Some(1));
    assert_eq!(fresh(u64::MAX - 1), Some(u64::MAX));
    assert_eq!(fresh(u64::MAX), None);
}

#[test]
fn a_commit_is_applied_once_and_only_onto_an_unmoved_base() {
    for done in BOOLS {
        for base in BOOLS {
            for clean in BOOLS {
                let got = adopt(done, base, clean);
                assert_eq!(got == Adopt::Apply, !done && base && clean);
                if got == Adopt::Apply {
                    assert_eq!(adopt(true, base, clean), Adopt::Again);
                }
            }
        }
    }
}

#[test]
fn a_lender_does_not_write_while_its_child_holds_the_tree() {
    assert!(writes(true, false, true));
    assert!(!writes(true, false, false));
    assert!(writes(true, true, false));
    assert!(!writes(false, true, true));
}

#[test]
fn only_a_parent_takes_an_ended_childs_own_tree_once_onto_an_unmoved_base() {
    for theirs in BOOLS {
        for own in BOOLS {
            for ended in BOOLS {
                for done in BOOLS {
                    for base in BOOLS {
                        for clean in BOOLS {
                            let got = taking((theirs, own, ended), (done, base, clean));
                            let applied = got == Taking::Take(Adopt::Apply);
                            assert_eq!(applied, theirs && own && ended && !done && base && clean);
                            if !theirs {
                                assert_eq!(got, Taking::NotTheirs);
                            }
                            if theirs && !own {
                                assert_eq!(got, Taking::NoTree);
                            }
                            if theirs && own && !ended {
                                assert_eq!(got, Taking::Running);
                            }
                        }
                    }
                }
            }
        }
    }
}
