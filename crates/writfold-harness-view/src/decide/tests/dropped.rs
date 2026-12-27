//! A letter that is no key of an armed box is counted, and the keyboard can
//! be given back to the prompt (#1504).
use super::*;

/// The box's last row, as text.
fn last(boxed: &Box, asks: &[AskRow]) -> String {
    let row = foot::row(boxed, asks, room(100));
    row.text
}

#[test]
fn a_letter_that_is_no_key_is_counted_in_the_key_row() {
    let asks = [plain(1)];
    let mut reader = Reader::new(&asks, true);
    assert!(!last(&reader.boxed, &asks).contains("dropped"));
    assert_eq!(reader.press(Key::Char('d'), &asks), []);
    let row = last(&reader.boxed, &asks);
    assert!(row.contains("1 letter dropped"), "{row}");
    for letter in ['i', 's', 'h'] {
        assert_eq!(reader.press(Key::Char(letter), &asks), []);
    }
    let row = last(&reader.boxed, &asks);
    assert!(row.contains("4 letters dropped"), "{row}");
    assert!(row.contains("ctrl+g to the prompt"), "{row}");
    // A letter that is a key, and Space, are not counted.
    for key in [Key::Char('k'), Key::Char('y'), Key::Char(' ')] {
        assert_eq!(reader.press(key, &asks), []);
    }
    assert!(last(&reader.boxed, &asks).contains("4 letters dropped"));
    // A key that is no character was meant for the box: the keys come back.
    reader.press(Key::Down, &asks);
    assert!(!last(&reader.boxed, &asks).contains("dropped"));
}

#[test]
fn a_letter_typed_as_words_is_not_dropped() {
    let asks = [plain(1)];
    let mut reader = Reader::new(&asks, false);
    reader.press(Key::Char('o'), &asks);
    reader.press(Key::Char('d'), &asks);
    assert_eq!(reader.boxed.draft().map(|d| d.typed.as_str()), Some("d"));
    assert!(!last(&reader.boxed, &asks).contains("dropped"));
}

#[test]
fn the_keyboard_given_back_leaves_a_row_that_says_how_to_answer() {
    let asks = [plain(1)];
    let mut reader = Reader::new(&asks, true);
    reader.press(Key::Char('d'), &asks);
    reader.boxed.arm(false);
    assert_eq!(
        last(&reader.boxed, &asks),
        crate::keyboard::row(room(100)).text
    );
    reader.boxed.arm(true);
    assert!(!last(&reader.boxed, &asks).contains("dropped"));
    assert_eq!(reader.press(Key::Enter, &asks).len(), 1, "nothing strays");
}

/// A question the box opens by itself counts as another; a tab the operator
/// opens does not.
#[test]
fn a_question_that_opens_by_itself_is_a_turn_of_its_own() {
    let asks = [plain(1), plain(2)];
    let mut reader = Reader::new(&asks, false);
    reader.press(Key::Right, &asks);
    reader.press(Key::Left, &asks);
    assert_eq!(reader.boxed.opened(), 0);
    reader.press(Key::Yes, &asks);
    assert_eq!(reader.boxed.opened(), 1);
    reader.press(Key::Yes, &asks);
    assert_eq!((reader.boxed.opened(), reader.boxed.open), (2, Tab::Review));
    assert!(!reader.boxed.answered());
    assert_eq!(reader.press(Key::Enter, &asks).len(), 2);
    assert!(reader.boxed.answered());
}
