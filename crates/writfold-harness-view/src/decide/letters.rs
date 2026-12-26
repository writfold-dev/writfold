//! What a key means: a letter where words are typed, or the key a letter
//! stands for where nothing is.
use super::Key;

/// A key that names a letter, where words are typed: the letter.
pub(super) fn typed(key: Key) -> Key {
    match key {
        Key::Yes => Key::Char('y'),
        Key::No => Key::Char('n'),
        Key::Other => Key::Char('o'),
        Key::Digit(n) => (char::from_digit(u32::from(n), 10)).map_or(Key::Digit(n), Key::Char),
        Key::Up
        | Key::Down
        | Key::PageDown
        | Key::PageUp
        | Key::Wheel(_)
        | Key::Left
        | Key::Right
        | Key::Next
        | Key::Prev
        | Key::Enter
        | Key::Esc
        | Key::Char(_)
        | Key::Backspace
        | Key::Shorter
        | Key::Longer
        | Key::Click(_)
        | Key::Back => key,
    }
}

/// A letter as the key it means where nothing is typed.
pub(super) fn meant(key: Key) -> Key {
    match key {
        Key::Char('y') => Key::Yes,
        Key::Char('n') => Key::No,
        Key::Char('o') => Key::Other,
        Key::Char('j') => Key::Down,
        Key::Char('k') => Key::Up,
        Key::Char('[') => Key::Shorter,
        Key::Char(']') => Key::Longer,
        Key::Char(_)
        | Key::Up
        | Key::Down
        | Key::PageDown
        | Key::PageUp
        | Key::Wheel(_)
        | Key::Left
        | Key::Right
        | Key::Next
        | Key::Prev
        | Key::Digit(_)
        | Key::Enter
        | Key::Esc
        | Key::Yes
        | Key::No
        | Key::Other
        | Key::Backspace
        | Key::Shorter
        | Key::Longer
        | Key::Click(_)
        | Key::Back => key,
    }
}

/// Whether `key` says which answer is meant, so Enter may follow (#1608).
pub(super) fn chooses(key: &Key) -> bool {
    use Key::{Click, Digit, Down, Esc, Left, Next, No, Other, Prev, Right, Up, Yes};
    matches!(
        key,
        Up | Down | Left | Right | Next | Prev | Yes | No | Other | Esc | Digit(_) | Click(_)
    )
}
