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
fn the_keyboard_given_back_stays_with_the_prompt_until_a_pause() {
    let asks = [plain(1)];
    let mut reader = Reader::new(&asks, true);
    reader.press(Key::Char('d'), &asks);
    // Long after the last key into the prompt.
    reader.boxed.typed_into_prompt(1);
    let back = reader.now + 10 * QUIET_MS;
    reader.boxed.tick(back, false);
    assert_eq!(reader.boxed.key(Key::Back, &asks), []);
    assert!(!reader.boxed.armed());
    reader.boxed.tick(back, true);
    // An older key, told again with each frame, does not shorten the wait.
    reader.boxed.typed_into_prompt(1);
    reader.boxed.tick(back + QUIET_MS - 1, true);
    assert!(!reader.boxed.armed());
    let row = last(&reader.boxed, &asks);
    assert!(row.contains("keys go to the prompt"), "{row}");
    for key in [Key::Char('y'), Key::Yes, Key::Enter, Key::Digit(1)] {
        assert_eq!(reader.boxed.key(key, &asks), []);
    }
    reader.boxed.tick(back + QUIET_MS, true);
    assert!(reader.boxed.armed());
    assert!(!last(&reader.boxed, &asks).contains("dropped"));
}
