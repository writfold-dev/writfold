use super::{Problem, field_problem};

#[test]
fn field_problem_empty_never_needs_a_kind() {
    assert_eq!(field_problem(false, 2, false, None, &[], &[1], &[]), None);
    assert_eq!(field_problem(true, 1, true, Some(1), &[], &[], &[]), None);
}

#[test]
fn field_problem_resolves_before_checking_diagnostics_or_keys() {
    for (listed, matches, rooted) in [
        (false, 1, true),
        (true, 0, true),
        (true, 2, true),
        (true, 1, false),
    ] {
        assert_eq!(
            field_problem(listed, matches, rooted, None, &[1], &[1], &[]),
            Some(Problem::Unresolved)
        );
    }
    for (errors, problem) in [(None, Problem::Unchecked), (Some(1), Problem::Invalid)] {
        assert_eq!(
            field_problem(true, 1, true, errors, &[1], &[1], &[]),
            Some(problem)
        );
    }
}

#[test]
fn field_problem_first_argument_then_protection_then_multiplicity() {
    let check = |keys: &[usize]| field_problem(true, 1, true, Some(0), keys, &[2], &[1, 2, 3, 3]);
    assert_eq!(check(&[1, 2, 2]), Some(Problem::Protected(1)));
    assert_eq!(check(&[3, 1, 2, 1]), Some(Problem::Duplicate(1)));
    assert_eq!(check(&[4, 2, 4]), Some(Problem::Duplicate(0)));
    assert_eq!(check(&[4, 2]), Some(Problem::Undeclared(0)));
    assert_eq!(check(&[1, 3, 4]), Some(Problem::Undeclared(2)));
    assert_eq!(
        field_problem(true, 1, true, Some(0), &[1], &[], &[]),
        Some(Problem::Undeclared(0))
    );
    assert_eq!(check(&[1]), None);
    assert_eq!(check(&[1, 3]), None);
    assert_eq!(check(&[3, 1]), None);
}
