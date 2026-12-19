//! Bounded checks of `wrap` (#471): no row is wider than the width, and no
//! letter is lost, for texts of up to [`CHARS`] characters from a small
//! alphabet (a letter, a wide letter, a space, a line break) and widths
//! 1 to [`WIDTH`]. Run over every case by the default tests. There is no
//! Kani harness: CBMC does not finish `wrap` (#471). Two attempts of 30
//! minutes each: a text of two characters from three symbols at any width to
//! 6 never left symbolic execution (the `str` search machinery, `memchr` and
//! `CharSearcher`, and `String` growth, are unwound for every path); a text of
//! one character at width 2 got to the solver and did not answer. So `wrap`
//! stays with the exhaustive tests below.
//! "Checked up to this", not proved for all sizes.

use super::wrap;

/// The longest text the tests wrap, in characters.
pub const CHARS: usize = 4;
/// The widest width the tests wrap to.
pub const WIDTH: usize = 4;

const ALPHABET: [char; 4] = ['a', 'W', ' ', '\n'];

/// The terminal's measure for the check: `W` is two cells wide.
fn measure(letter: char) -> usize {
    if letter == 'W' { 2 } else { 1 }
}

fn is_letter(c: &char) -> bool {
    *c == 'a' || *c == 'W'
}

/// `codes` (an index into the alphabet each) wrapped to `width`.
#[cfg(any(test, kani))]
pub fn holds(codes: &[u8], width: usize) {
    let mut text = String::new();
    for code in codes {
        text.push(ALPHABET[usize::from(*code) % ALPHABET.len()]);
    }
    let rows = wrap(&text, width, measure);
    // A row is no wider than the width, unless one letter alone is wider.
    for row in &rows {
        let cells: usize = row.chars().map(measure).sum();
        let letters = row.chars().fold(0_usize, |n, _| n + 1);
        assert!(cells <= width || letters == 1);
    }
    // No letter is lost or made up, and they come out in order.
    let mut want = text.chars().filter(is_letter);
    for row in &rows {
        for letter in row.chars().filter(is_letter) {
            assert!(want.next() == Some(letter));
        }
    }
    assert!(want.next().is_none());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_fit_and_no_letter_is_lost_for_every_text_up_to_four_characters() {
        let mut cases = 0_u32;
        for len in 0..=CHARS {
            for code in 0..4_u32.pow(u32::try_from(len).unwrap_or(0)) {
                let mut codes = [0_u8; CHARS];
                let mut rest = code;
                for slot in codes.iter_mut().take(len) {
                    *slot = u8::try_from(rest % 4).unwrap_or(0);
                    rest /= 4;
                }
                for width in 1..=WIDTH {
                    holds(&codes[..len], width);
                    cases += 1;
                }
            }
        }
        // 1 + 4 + 16 + 64 + 256 texts at four widths.
        assert_eq!(cases, 341 * 4);
    }
}
