use super::*;

const LIVES: [Lifetime<i64>; 4] = [
    Lifetime::Immutable,
    Lifetime::Never,
    Lifetime::Token(10),
    Lifetime::Default(10),
];

#[test]
fn the_expiry_boundary_is_the_citation_rule() {
    let life = Lifetime::Token(10);
    assert_eq!(action(false, Some(100), life, 110), Action::Reuse);
    assert_eq!(action(false, Some(100), life, 111), Action::Fetch);
    assert_eq!(action(true, Some(100), life, 111), Action::Miss);
    assert_eq!(action(true, Some(100), life, 110), Action::Reuse);
}

#[test]
fn offline_never_fetches() {
    for life in LIVES {
        for stored in [None, Some(0), Some(95), Some(-5)] {
            assert_ne!(action(true, stored, life, 100), Action::Fetch);
        }
    }
}

#[test]
fn no_stored_copy_fetches_or_misses() {
    assert_eq!(action(false, None, Lifetime::Never, 5), Action::Fetch);
    assert_eq!(action(true, None, Lifetime::Never, 5), Action::Miss);
}

#[test]
fn a_reused_copy_keeps_its_own_time() {
    assert_eq!(seen(Action::Reuse, Some(7), 100), Some(7));
    assert_eq!(seen(Action::Fetch, Some(7), 100), Some(100));
    assert_eq!(seen(Action::Miss, Some(7), 100), None);
}

#[test]
fn publish_writes_only_to_an_absent_path() {
    assert_eq!(publish(Held::Absent), Publish::Write);
    assert_eq!(publish(Held::Same), Publish::Keep);
    assert_eq!(publish(Held::Other), Publish::Conflict);
}

#[test]
fn kept_needs_the_record_and_a_path_that_is_not_other() {
    for same in [false, true] {
        for held in [Held::Absent, Held::Same, Held::Other] {
            let kept = stored(same, held) == Outcome::Kept;
            assert_eq!(kept, same && held != Held::Other);
        }
    }
}

#[test]
fn exit_is_whole_only_when_every_seed_is_kept_or_reused() {
    use Outcome::*;
    assert_eq!(exit(&[]), Exit::Whole);
    assert_eq!(exit(&[Kept, Reused]), Exit::Whole);
    for bad in [Unavailable, Denied, Gone, NotExamined] {
        assert_eq!(exit(&[Kept, bad, Reused]), Exit::Incomplete);
    }
    assert_eq!(exit(&[Gone, Error, Kept]), Exit::Error);
    assert_eq!(exit(&[Error, Gone]), Exit::Error);
}

#[test]
fn robots_stops_a_forbidden_or_unreadable_origin_and_never_keeps() {
    assert_eq!(robots(Robots::Allows), None);
    assert_eq!(robots(Robots::Missing), None);
    assert_eq!(robots(Robots::Forbids), Some(Outcome::Denied));
    assert_eq!(robots(Robots::Failed), Some(Outcome::Unavailable));
    for r in [Robots::Forbids, Robots::Failed] {
        let stopped = robots(r).unwrap_or(Outcome::Kept);
        assert_eq!(exit(&[stopped]), Exit::Incomplete);
    }
}

#[test]
fn a_redirect_is_followed_only_to_a_listed_origin_inside_the_budget() {
    assert!(follow(true, 0, 5));
    assert!(follow(true, 4, 5));
    assert!(!follow(true, 5, 5));
    assert!(!follow(false, 0, 5));
    assert!(!follow(true, 0, 0));
}

#[test]
fn a_body_is_within_the_cap_up_to_and_including_it() {
    assert!(within(0, 0));
    assert!(within(10, 10));
    assert!(!within(11, 10));
}

fn ok_item(key: u64, outcome: Outcome) -> Item {
    Item {
        key,
        outcome,
        named: true,
        bytes: true,
        dated: true,
        fresh: true,
        bare: true,
    }
}

fn whole_facts() -> ReportFacts {
    ReportFacts {
        may: false,
        left: 0,
        stop: Stop::Done,
        blocking: 0,
        claimed: Verdict::Whole,
        titled: true,
    }
}

#[test]
fn border_gate_and_confirmations_match_ground_cases() {
    use Outcome::*;
    assert_eq!(exit(&[Kept, Reused, Confirmed]), Exit::Whole);
    assert_eq!(exit(&[Kept, Withheld]), Exit::Incomplete);

    let f = whole_facts();
    assert_eq!(
        gate(
            &[1, 2, 3],
            &[ok_item(1, Kept), ok_item(2, Reused), ok_item(3, Confirmed)],
            &f
        ),
        Gate::Pass
    );
    assert_eq!(gate(&[], &[ok_item(1, Kept)], &f), Gate::Unknown);
    assert_eq!(
        gate(&[1, 2], &[ok_item(1, Kept), ok_item(2, Gone)], &f),
        Gate::Fail
    );
    assert_eq!(
        gate(
            &[1],
            &[ok_item(1, Kept)],
            &ReportFacts {
                claimed: Verdict::Incomplete,
                ..f
            }
        ),
        Gate::Unknown
    );
    assert_eq!(
        gate(
            &[1],
            &[ok_item(1, Kept)],
            &ReportFacts { titled: false, ..f }
        ),
        Gate::Fail
    );
    let withheld = Item {
        key: 1,
        outcome: Withheld,
        named: false,
        bytes: false,
        dated: false,
        fresh: false,
        bare: true,
    };
    assert_eq!(gate(&[1], &[withheld], &f), Gate::Unknown);
    assert_eq!(
        gate(&[1], &[withheld], &ReportFacts { may: true, ..f }),
        Gate::Pass
    );
    assert_eq!(
        gate(&[1], &[ok_item(1, Kept), ok_item(1, Kept)], &f),
        Gate::Fail
    );

    assert_eq!(after(Contact::NotModified(true)), Confirmed);
    assert_eq!(seen_after(9, Contact::NotModified(true), 16), 16);
    assert_eq!(row_seen(9, Contact::NotModified(true), 16), Some(16));
    assert_eq!(after(Contact::NotModified(false)), Error);
    assert_eq!(seen_after(9, Contact::NotModified(false), 16), 9);
    assert_eq!(row_seen(9, Contact::NotModified(false), 16), None);
    assert_eq!(after(Contact::Body(false)), Kept);
    assert_eq!(seen_after(9, Contact::Body(false), 15), 9);
    assert_eq!(row_seen(9, Contact::Body(false), 15), Some(15));
    assert_eq!(after(Contact::None), Reused);
    assert_eq!(seen_after(9, Contact::None, 16), 9);
    assert_eq!(row_seen(9, Contact::None, 16), Some(9));
}
