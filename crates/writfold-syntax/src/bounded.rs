//! Bounded checks of the lexer's one way of moving (#1457): for any bytes of
//! a valid text, any place on a character's boundary and any length a rule
//! may answer, the next place is further on, inside the text and on a
//! boundary. Every span is made from two such places, so this is what keeps
//! spans in order, apart and whole, for every table and rule.
//! "Checked up to this", not proved for all sizes.
use crate::engine::advance;

/// The longest text a check builds.
pub const BYTES: usize = 6;

/// `at` is in `text` and on a boundary.
#[cfg(any(test, kani))]
pub fn holds(text: &str, at: usize, len: usize) {
    let end = advance(text.as_bytes(), at, len);
    assert!(end > at);
    assert!(end <= text.len());
    assert!(text.is_char_boundary(end));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_goes_forward_to_a_boundary_from_every_place_of_every_short_text() {
        const LETTERS: [char; 4] = ['a', 'é', '界', '👩'];
        let mut texts = vec![String::new()];
        for _ in 0..BYTES {
            let longer: Vec<String> = (texts.iter())
                .flat_map(|text| LETTERS.map(|letter| format!("{text}{letter}")))
                .collect();
            texts.extend(longer);
            texts.sort_unstable();
            texts.dedup();
        }
        for text in &texts {
            for (at, _) in text.char_indices() {
                for len in 0..=text.len() + 1 {
                    holds(text, at, len);
                }
                holds(text, at, usize::MAX);
            }
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(8)]
    fn a_step_goes_forward_to_a_boundary() {
        let bytes: [u8; BYTES] = kani::any();
        let used: usize = kani::any();
        kani::assume(used <= BYTES);
        let Some(Ok(text)) = bytes.get(..used).map(std::str::from_utf8) else {
            return;
        };
        let at: usize = kani::any();
        kani::assume(at < used && text.is_char_boundary(at));
        holds(text, at, kani::any());
    }
}
