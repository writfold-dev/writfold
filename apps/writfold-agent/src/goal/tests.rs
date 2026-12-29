use super::*;

fn words(words: &str) -> Stated {
    Stated {
        words: words.into(),
        until: None,
        ..Stated::default()
    }
}

#[test]
fn one_goal_at_a_time_and_an_end_needs_one() {
    let goal = Shared::default();
    assert_eq!(goal.end(How::Dropped), None);
    assert_eq!(goal.note(), None);
    assert!(goal.set(words("merged"), true).is_some());
    assert_eq!(goal.set(words("another"), true), None);
    assert!(goal.note().is_some_and(|note| note.contains("merged")));
    assert_eq!(goal.end(How::Dropped), Some(Happened::Ended(How::Dropped)));
    assert_eq!(goal.at_stop(), None);
}
