//! Every site decision, standing, answer and branch over the path lists
//! that matter, checked against the laws in the module documentation.
use super::*;
use crate::native::approval::effective;

const SITES: [Decision; 3] = [Decision::Pass, Decision::Ask, Decision::Deny];
const STANDINGS: [Standing; 3] = [Standing::Held, Standing::Ask, Standing::Off];
const ANSWERS: [Option<Approval>; 5] = [
    None,
    Some(Approval::Once(7)),
    Some(Approval::Once(8)),
    Some(Approval::Session(1)),
    Some(Approval::Session(2)),
];
const BRANCHES: [Option<u64>; 3] = [None, Some(1), Some(2)];

fn call(branch: Option<u64>) -> Call {
    Call {
        fresh: None,
        branch,
        digest: 7,
    }
}

const ONE: [Place; 1] = [Place::Inside];

#[test]
fn a_commit_is_held_or_answered_for_this_very_call() {
    for site in SITES {
        for standing in STANDINGS {
            for answer in ANSWERS {
                for branch in BRANCHES {
                    for present in [false, true] {
                        let got = admit(
                            true,
                            true,
                            site,
                            standing,
                            &ONE,
                            call(branch),
                            answer,
                            present,
                        );
                        let once = answer == Some(Approval::Once(7));
                        let session = match answer {
                            Some(Approval::Session(on)) => {
                                site == Decision::Pass && branch == Some(on)
                            }
                            None | Some(Approval::Once(_)) => false,
                        };
                        let want = if site == Decision::Deny {
                            Admission::Refuse(Refusal::Rule)
                        } else if standing == Standing::Off {
                            Admission::Refuse(Refusal::Off)
                        } else if (site == Decision::Pass && standing == Standing::Held)
                            || once
                            || session
                        {
                            Admission::Commit
                        } else if present {
                            Admission::Ask
                        } else {
                            Admission::Refuse(Refusal::Operator)
                        };
                        assert_eq!(got, want, "{site:?} {standing:?} {answer:?} {branch:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn both_grants_are_needed_whatever_was_approved() {
    for (write, commit) in [(false, false), (false, true), (true, false)] {
        let got = admit(
            write,
            commit,
            Decision::Pass,
            Standing::Held,
            &ONE,
            call(Some(1)),
            Some(Approval::Once(7)),
            true,
        );
        assert_eq!(got, Admission::Refuse(Refusal::Grant));
    }
}

fn over(paths: &[Place], fresh: Option<Fresh>) -> Admission {
    let asked = Call {
        fresh,
        ..call(Some(1))
    };
    admit(
        true,
        true,
        Decision::Pass,
        Standing::Held,
        paths,
        asked,
        None,
        true,
    )
}

#[test]
fn every_path_lies_inside_the_tree_and_there_is_one() {
    use Place::{Inside, Missing, Outside, Reserved};
    assert_eq!(over(&[], None), Admission::Refuse(Refusal::Empty));
    assert_eq!(over(&[Inside, Inside], None), Admission::Commit);
    for (place, why) in [
        (Reserved, Refusal::Reserved),
        (Outside, Refusal::Outside),
        (Missing, Refusal::Missing),
    ] {
        assert_eq!(over(&[place], None), Admission::Refuse(why));
        assert_eq!(over(&[Inside, Inside, place], None), Admission::Refuse(why));
        assert_eq!(over(&[place, Inside], None), Admission::Refuse(why));
    }
}

#[test]
fn a_new_branch_is_well_named_and_new() {
    let fresh = |well_formed, exists| {
        Some(Fresh {
            well_formed,
            exists,
        })
    };
    assert_eq!(over(&ONE, fresh(true, false)), Admission::Commit);
    assert_eq!(
        over(&ONE, fresh(true, true)),
        Admission::Refuse(Refusal::Exists)
    );
    for exists in [false, true] {
        assert_eq!(
            over(&ONE, fresh(false, exists)),
            Admission::Refuse(Refusal::Name)
        );
    }
}

#[test]
fn a_project_never_adds_a_commit() {
    for site in SITES {
        for project in STANDINGS {
            for operator in STANDINGS {
                for answer in ANSWERS {
                    let at = |s| admit(true, true, site, s, &ONE, call(Some(1)), answer, true);
                    if at(effective(project, operator)) == Admission::Commit {
                        assert_eq!(at(operator), Admission::Commit);
                    }
                }
            }
        }
    }
}

#[test]
fn a_commit_approval_says_nothing_of_a_push() {
    for branch in BRANCHES {
        assert_eq!(covers(1, Act::Commit, branch), branch == Some(1));
        assert!(!covers(1, Act::Push, branch));
        assert!(!covers(1, Act::Post, branch));
    }
}

#[test]
fn push_is_publish_and_exact() {
    let ok = PushCall {
        branch_exists: true,
        remote_exists: true,
        force: false,
        digest: 7,
    };
    let commit_yes = Some(PushAnswer {
        act: Act::Commit,
        approval: Approval::Once(7),
    });
    assert_eq!(
        admit_push(
            true,
            Decision::Pass,
            Standing::Held,
            Standing::Ask,
            ok,
            commit_yes,
            true
        ),
        PushAdmission::Ask
    );
    let yes = Some(PushAnswer {
        act: Act::Push,
        approval: Approval::Once(7),
    });
    assert_eq!(
        admit_push(
            true,
            Decision::Pass,
            Standing::Off,
            Standing::Ask,
            ok,
            yes,
            true
        ),
        PushAdmission::Push
    );
    let moved = PushCall { digest: 8, ..ok };
    assert_eq!(
        admit_push(
            true,
            Decision::Pass,
            Standing::Held,
            Standing::Ask,
            moved,
            yes,
            true
        ),
        PushAdmission::Ask
    );
}

#[test]
fn push_never_forced_and_checks_prerequisites() {
    let ok = PushCall {
        branch_exists: true,
        remote_exists: true,
        force: false,
        digest: 7,
    };
    let yes = Some(PushAnswer {
        act: Act::Push,
        approval: Approval::Once(7),
    });
    let forced = PushCall { force: true, ..ok };
    assert_eq!(
        admit_push(
            true,
            Decision::Pass,
            Standing::Held,
            Standing::Held,
            forced,
            yes,
            true
        ),
        PushAdmission::Refuse(PushRefusal::Force)
    );
    assert_eq!(
        admit_push(
            false,
            Decision::Pass,
            Standing::Held,
            Standing::Held,
            ok,
            yes,
            true
        ),
        PushAdmission::Refuse(PushRefusal::Grant)
    );
    let no_branch = PushCall {
        branch_exists: false,
        ..ok
    };
    assert_eq!(
        admit_push(
            true,
            Decision::Pass,
            Standing::Held,
            Standing::Held,
            no_branch,
            yes,
            true
        ),
        PushAdmission::Refuse(PushRefusal::Branch)
    );
    let no_remote = PushCall {
        remote_exists: false,
        ..ok
    };
    assert_eq!(
        admit_push(
            true,
            Decision::Pass,
            Standing::Held,
            Standing::Held,
            no_remote,
            yes,
            true
        ),
        PushAdmission::Refuse(PushRefusal::Remote)
    );
}
