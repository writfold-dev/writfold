use super::*;

#[test]
fn an_origin_needs_the_operator_and_a_project_can_only_remove_it() {
    for in_operator in [false, true] {
        for project in [None, Some(false), Some(true)] {
            let got = allowed(in_operator, project);
            assert_eq!(got, in_operator && project.unwrap_or(true));
            assert!(!got || in_operator, "never widens");
        }
    }
    assert!(
        !allowed(false, Some(true)),
        "a project cannot add an origin"
    );
    assert!(!allowed(false, None), "no operator list, no web");
}

#[test]
fn an_approval_covers_exactly_its_own_origin() {
    assert!(covers(3, 3));
    assert!(!covers(3, 4));
}

#[test]
fn a_web_result_never_witnesses_a_read() {
    for recorded in [false, true] {
        for whole in [false, true] {
            assert!(!saw(recorded, whole));
        }
    }
}
