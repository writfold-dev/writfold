use super::*;
use crate::decision::STATES;
use Fact::{Met, Unknown, Unmet};

#[test]
fn live_matches_the_why_answer_set_and_keeps_unresolved_separate() {
    for state in STATES {
        assert_eq!(live(state) == Unknown, state == State::Other);
        assert_eq!(
            live(state) == Met,
            matches!(
                state.name(),
                "accepted" | "applied" | "verified" | "landing"
            )
        );
    }
}

#[test]
fn scope_needs_two_complete_comparisons_and_no_condition() {
    for subject in [None, Some(true), Some(false)] {
        for qualifiers in [None, Some(true), Some(false)] {
            assert_eq!(scope(subject, qualifiers, false), Unknown);
            let expected = match subject.zip(qualifiers) {
                None => Unknown,
                Some((a, b)) if a && b => Met,
                Some(_) => Unmet,
            };
            assert_eq!(scope(subject, qualifiers, true), expected);
        }
    }
}

#[test]
fn resolve_never_promotes_an_inference_or_guesses_a_missing_end() {
    let facts = [Met, Unmet, Unknown];
    for left in facts {
        for right in facts {
            for applies in facts {
                let all = [left, right, applies];
                for origin in [
                    DisputeOrigin::Authored,
                    DisputeOrigin::Inferred,
                    DisputeOrigin::Retired,
                    DisputeOrigin::Unknown,
                ] {
                    let check = |sourced| resolve(origin, sourced, left, right, applies);
                    assert_eq!(check(false), Finding::Unknown);
                    let expected = match origin {
                        DisputeOrigin::Retired => Finding::Out,
                        DisputeOrigin::Unknown => Finding::Unknown,
                        _ if all.contains(&Unknown) => Finding::Unknown,
                        _ if all.contains(&Unmet) => Finding::Out,
                        DisputeOrigin::Authored => Finding::Declared,
                        DisputeOrigin::Inferred => Finding::Inferred,
                    };
                    assert_eq!(check(true), expected);
                    assert_eq!(resolve(origin, true, right, left, applies), expected);
                }
            }
        }
    }
}

#[test]
fn report_keeps_each_witness_and_each_gap_before_any_detail_cut() {
    use Finding::{Declared, Inferred, Out};
    let notice = |finding, shown| Notice { finding, shown };
    let expected = |found, partial| Report { found, partial };
    assert_eq!(report(&[], false), expected(Unmet, false));
    assert_eq!(report(&[], true), expected(Unknown, true));
    for shown in [false, true] {
        let out = notice(Out, shown);
        let inference = notice(Inferred, shown);
        let missing = notice(Finding::Unknown, shown);
        let witness = notice(Declared, shown);
        assert_eq!(report(&[out], false), report(&[], false));
        assert_eq!(report(&[missing], false), report(&[], true));
        assert_eq!(report(&[inference], false), expected(Unmet, !shown));
        assert_eq!(report(&[witness], false), expected(Met, !shown));
        for cut in [false, true] {
            let mut rows = [witness, inference, out, out, out, out, out];
            let mut gaps = [witness, missing, out, out, out, out, out];
            for _ in 0..rows.len() {
                assert_eq!(report(&rows, cut), expected(Met, cut || !shown));
                assert_eq!(report(&gaps, cut), expected(Met, true));
                rows.rotate_left(1);
                gaps.rotate_left(1);
            }
        }
    }
}

#[test]
fn report_keeps_a_declaration_past_five_and_counts_hidden_inferences_as_gaps() {
    let shown = Notice {
        finding: Finding::Inferred,
        shown: true,
    };
    let hidden = Notice {
        finding: Finding::Declared,
        shown: false,
    };
    let five = [shown; 5];
    let six = [shown, shown, shown, shown, shown, hidden];
    assert_eq!(report(&five, false).found, Unmet);
    let report_with_gap = Report {
        found: Met,
        partial: true,
    };
    assert_eq!(report(&six, false), report_with_gap);
    let declared = Notice {
        shown: true,
        ..hidden
    };
    let inference = Notice {
        shown: false,
        ..shown
    };
    assert_eq!(report(&[declared, inference], false), report_with_gap);
}
