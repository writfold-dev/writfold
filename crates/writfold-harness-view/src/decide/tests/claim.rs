//! The model's claim of the goal (#1600): no key alone ends it.
use super::*;
use writfold_harness::question::Choice;

fn claimed() -> [AskRow; 1] {
    let mut row = query(1, false, true);
    if let Some(question) = row.question.as_mut() {
        question.options = vec![
            ("Yes, it is reached".into(), "the goal ends".into()),
            ("No, go on".into(), "the work continues".into()),
        ];
        question.claim = true;
    }
    [row]
}

fn yes(keys: &[Key]) -> bool {
    chose(&claimed()[0], keys) == Some(Choice::Picks(vec![1]))
}

#[test]
fn a_yes_takes_two_deliberate_keys() {
    for alone in [Key::Enter, Key::Digit(1), Key::Yes, Key::Esc, Key::No] {
        assert!(!yes(std::slice::from_ref(&alone)), "{alone:?}");
    }
    assert!(yes(&[Key::Digit(1), Key::Enter]));
    assert!(yes(&[Key::Yes, Key::Enter]));
    assert!(yes(&[Key::Up, Key::Enter]));
    let no = Some(Choice::Picks(vec![2]));
    assert_eq!(chose(&claimed()[0], &[Key::Enter]), no);
    assert_eq!(chose(&claimed()[0], &[Key::No]), no);
}
