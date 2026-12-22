//! Every law of `Calculus.Session`, checked on the function itself for every
//! journal of up to five lines.
use super::{Opening, opening};
use alloc::vec::Vec;

/// Every journal of up to five lines, with and without a tail, free or held.
fn every() -> impl Iterator<Item = (Vec<bool>, bool, bool)> {
    (0..=5u32).flat_map(|len| {
        (0..1u32 << (len + 2)).map(move |bits| {
            let lines = (0..len).map(|i| bits >> (i + 2) & 1 == 1).collect();
            (lines, bits & 1 == 1, bits & 2 == 2)
        })
    })
}

#[test]
fn the_answer_is_the_law_for_every_small_journal() {
    let mut seen = 0;
    for (lines, tail, held) in every() {
        let bad = lines.iter().position(|parses| !parses);
        let want = match (held, bad, tail) {
            (true, ..) => Opening::Held,
            (false, Some(at), _) => Opening::Damaged(at),
            (false, None, true) => Opening::Torn,
            (false, None, false) => Opening::Open,
        };
        assert_eq!(opening(&lines, tail, held), want, "{lines:?} {tail} {held}");
        seen += 1;
    }
    assert_eq!(seen, 4 * 63);
}
