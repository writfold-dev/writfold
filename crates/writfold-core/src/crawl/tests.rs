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
