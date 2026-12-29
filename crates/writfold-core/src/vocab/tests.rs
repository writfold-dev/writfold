use super::*;

#[test]
fn the_tables() {
    assert_eq!(placed(Fact::Unmet, Fact::Unknown), Fit::Free);
    assert_eq!(placed(Fact::Unknown, Fact::Met), Fit::Untyped);
    assert_eq!(placed(Fact::Met, Fact::Met), Fit::Fits);
    assert_eq!(placed(Fact::Met, Fact::Unmet), Fit::Misfit);
    assert_eq!(placed(Fact::Met, Fact::Unknown), Fit::Untyped);
    assert_eq!(all(&[]), Fit::Free);
    assert_eq!(all(&[Fit::Fits, Fit::Untyped, Fit::Misfit]), Fit::Misfit);
    assert_eq!(all(&[Fit::Free, Fit::Untyped, Fit::Fits]), Fit::Untyped);
    assert_eq!(all(&[Fit::Free, Fit::Fits]), Fit::Fits);
    assert!(admits(&Fit::Free) && !admits(&Fit::Untyped));
    assert_eq!(conforms(0, 0, 0), Fact::Unknown);
    assert_eq!(conforms(3, 0, 1), Fact::Unknown);
    assert_eq!(conforms(3, 1, 1), Fact::Unmet);
    assert_eq!(conforms(3, 0, 0), Fact::Met);
}

#[test]
fn a_chain_is_searched_up_and_a_cycle_ends() {
    let up = [Up::Parent(1), Up::Parent(2), Up::Root, Up::Root];
    assert_eq!(is_a(&up, &[false, false, true, false], 0), Fact::Met);
    assert_eq!(is_a(&up, &[false, false, false, true], 0), Fact::Unmet);
    assert_eq!(is_a(&up, &[true, false, false, false], 0), Fact::Met);
    let cycle = [Up::Parent(1), Up::Parent(0)];
    assert_eq!(is_a(&cycle, &[false, false], 0), Fact::Unknown);
    assert_eq!(is_a(&cycle, &[false, true], 0), Fact::Met);
    let unread = [Up::Parent(1), Up::Unread];
    assert_eq!(is_a(&unread, &[false, false], 0), Fact::Unknown);
    assert_eq!(is_a(&[Up::Root], &[false], 5), Fact::Unknown);
    assert_eq!(is_a(&[Up::Root], &[true], 0), Fact::Met);
    assert_eq!(is_a(&[], &[], 0), Fact::Unknown);
}

#[test]
fn values_are_typed_without_coercion() {
    let int = Shape::Int(Some(0), Some(10));
    assert_eq!(typed(&int, &Seen::Int(10), false), Fact::Met);
    assert_eq!(typed(&int, &Seen::Int(11), false), Fact::Unmet);
    assert_eq!(typed(&int, &Seen::Int(-1), false), Fact::Unmet);
    let below = Shape::Int(None, Some(3));
    assert_eq!(typed(&below, &Seen::Int(-9), false), Fact::Met);
    let above = Shape::Int(Some(3), None);
    assert_eq!(typed(&above, &Seen::Int(99), false), Fact::Met);
    assert_eq!(typed(&int, &Seen::Text, true), Fact::Unmet);
    assert_eq!(typed(&int, &Seen::Bool, true), Fact::Unmet);
    assert_eq!(typed(&Shape::Text, &Seen::Int(1), true), Fact::Unmet);
    assert_eq!(typed(&Shape::Bool, &Seen::Int(1), true), Fact::Unmet);
    assert_eq!(typed(&Shape::Text, &Seen::Text, false), Fact::Met);
    assert_eq!(typed(&Shape::Bool, &Seen::Bool, false), Fact::Met);
    assert_eq!(typed(&Shape::OneOf, &Seen::Text, true), Fact::Met);
    assert_eq!(typed(&Shape::OneOf, &Seen::Text, false), Fact::Unmet);
    assert_eq!(typed(&Shape::OneOf, &Seen::Int(1), true), Fact::Unmet);
    assert_eq!(typed(&Shape::Text, &Seen::Null, true), Fact::Unmet);
    assert_eq!(typed(&Shape::Text, &Seen::Other, true), Fact::Unmet);
    for shape in [Shape::Text, int, Shape::Bool, Shape::OneOf] {
        assert_eq!(typed(&shape, &Seen::Unread, true), Fact::Unknown);
    }
}

#[test]
fn a_short_name_prefers_its_own_namespace() {
    assert_eq!(scoped(1, 1), Scope::Own);
    assert_eq!(scoped(1, 0), Scope::Own);
    assert_eq!(scoped(2, 1), Scope::Ambiguous);
    assert_eq!(scoped(0, 1), Scope::Root);
    assert_eq!(scoped(0, 2), Scope::Ambiguous);
    assert_eq!(scoped(0, 0), Scope::Missing);
}

#[test]
fn a_link_end_is_its_id_first() {
    assert_eq!(link_end(true, 0), End::Id);
    assert_eq!(link_end(true, 2), End::Id);
    assert_eq!(link_end(false, 1), End::Name);
    assert_eq!(link_end(false, 2), End::Ambiguous);
    assert_eq!(link_end(false, 0), End::Missing);
    for whole in [false, true] {
        for id in [false, true] {
            for named in [0, 1, 2] {
                assert_eq!(link_end_told(true, whole, id, named), End::Ambiguous);
            }
        }
        assert_eq!(link_end_told(false, whole, true, 0), End::Id);
        assert_eq!(link_end_told(false, whole, true, 2), End::Id);
    }
    for named in [0, 1, 2] {
        assert_eq!(link_end_told(false, false, false, named), End::Ambiguous);
        assert_eq!(
            link_end_told(false, true, false, named),
            link_end(false, named)
        );
    }
}

#[test]
fn a_link_counts_and_a_key_is_present() {
    for told in [true, false] {
        for last in [true, false] {
            assert_eq!(live(true, told, last), Fact::Unmet);
        }
    }
    assert_eq!(live(false, false, true), Fact::Unknown);
    assert_eq!(live(false, true, true), Fact::Unmet);
    assert_eq!(live(false, true, false), Fact::Met);
    for typed in [true, false] {
        assert!(present(Held::Text, typed) && present(Held::Number, typed));
        assert!(present(Held::List(true), typed) && !present(Held::List(false), typed));
        for held in [Held::Absent, Held::Null, Held::Blank, Held::Object] {
            assert!(!present(held, typed));
        }
        assert_eq!(present(Held::Bool, typed), typed);
    }
    assert_eq!(fit_is(Fit::Misfit, Fit::Misfit), Fact::Met);
    assert_eq!(fit_is(Fit::Fits, Fit::Misfit), Fact::Unmet);
    assert_eq!(fit_is(Fit::Untyped, Fit::Misfit), Fact::Unknown);
    assert_eq!(fit_is(Fit::Untyped, Fit::Untyped), Fact::Met);
    assert_eq!(presence(Held::Bool, false, true), Fact::Unmet);
    assert_eq!(presence(Held::Bool, false, false), Fact::Unknown);
    assert_eq!(presence(Held::Bool, true, false), Fact::Met);
    assert_eq!(presence(Held::Text, false, false), Fact::Met);
    assert_eq!(presence(Held::Absent, false, false), Fact::Unmet);
    assert_eq!(count_fit(Fact::Met, Fact::Met), Fit::Fits);
    assert_eq!(count_fit(Fact::Met, Fact::Unmet), Fit::Misfit);
    assert_eq!(count_fit(Fact::Met, Fact::Unknown), Fit::Untyped);
    assert_eq!(count_fit(Fact::Unknown, Fact::Met), Fit::Untyped);
    assert_eq!(count_fit(Fact::Unmet, Fact::Unmet), Fit::Free);
}

#[test]
fn the_counts() {
    assert_eq!(counted(Ask::One, true, &[4]), Fact::Met);
    assert_eq!(counted(Ask::One, false, &[4]), Fact::Unknown);
    assert_eq!(counted(Ask::One, true, &[]), Fact::Unmet);
    assert_eq!(counted(Ask::One, false, &[]), Fact::Unknown);
    assert_eq!(counted(Ask::Some, false, &[4]), Fact::Met);
    assert_eq!(counted(Ask::Some, false, &[]), Fact::Unknown);
    assert_eq!(counted(Ask::AtMostOne, true, &[]), Fact::Met);
    assert_eq!(counted(Ask::AtMostOne, false, &[]), Fact::Unknown);
    assert_eq!(counted(Ask::One, true, &[4, 4, 4]), Fact::Met);
    for ask in [Ask::AtMostOne, Ask::One] {
        assert_eq!(counted(ask, true, &[4, 5]), Fact::Unmet);
        assert_eq!(counted(ask, false, &[4, 5]), Fact::Unmet);
        assert_eq!(counted(ask, false, &[4, 4, 5]), Fact::Unmet);
    }
    assert_eq!(counted(Ask::Some, true, &[4, 5]), Fact::Met);
    for ask in [Ask::Some, Ask::AtMostOne, Ask::One] {
        assert_eq!(
            counted(ask, true, &[1, 2, 3]),
            counted(ask, true, &[3, 1, 2])
        );
    }
    assert!(!differs(&[]) && !differs(&[2, 2]) && differs(&[2, 2, 3]));
}
