//! Every short text, needle and replacement over a two-letter alphabet,
//! against a literal oracle. The theorems in `proofs/Calculus/Splice.lean`
//! hold for every length.
use super::*;
use alloc::{vec, vec::Vec};

fn words(max: usize) -> Vec<Vec<u8>> {
    let mut all = vec![Vec::new()];
    let mut layer = vec![Vec::new()];
    for _ in 0..max {
        let mut next = Vec::new();
        for w in &layer {
            for c in *b"ab" {
                let mut v = w.clone();
                v.push(c);
                next.push(v);
            }
        }
        all.extend(next.iter().cloned());
        layer = next;
    }
    all
}

fn oracle(text: &[u8], before: &[u8], after: &[u8]) -> Splice {
    if before.is_empty() {
        return Splice::Refused(Balk::Empty);
    }
    let hits: Vec<usize> = (0..text.len())
        .filter(|&i| text[i..].starts_with(before))
        .collect();
    match hits.as_slice() {
        [] => Splice::Refused(Balk::Absent),
        [at] => {
            let mut out = text[..*at].to_vec();
            out.extend_from_slice(after);
            out.extend_from_slice(&text[at + before.len()..]);
            Splice::Applied(out)
        }
        _ => Splice::Refused(Balk::Ambiguous),
    }
}

#[test]
fn every_short_edit_matches_the_oracle() {
    let texts = words(5);
    let small = words(2);
    for text in &texts {
        for before in &small {
            for after in &small {
                let got = apply(text, before, after, Some(b"d"), 3, b"d", 3);
                assert_eq!(
                    got,
                    oracle(text, before, after),
                    "{text:?} {before:?} {after:?}"
                );
            }
        }
    }
}

#[test]
fn a_stale_or_missing_read_refuses_first() {
    let t = b"abc";
    assert_eq!(
        apply(t, b"b", b"x", None, 0, b"d", 0),
        Splice::Refused(Balk::Unread)
    );
    assert_eq!(
        apply(t, b"b", b"x", Some(b"e"), 0, b"d", 0),
        Splice::Refused(Balk::Stale)
    );
    assert_eq!(
        apply(t, b"b", b"x", Some(b"d"), 0, b"d", 1),
        Splice::Refused(Balk::Stale)
    );
    assert_eq!(
        apply(t, b"b", b"x", Some(b""), 0, b"", 0),
        Splice::Refused(Balk::Stale)
    );
    assert_eq!(
        apply(t, b"b", b"x", Some(b"d"), 1, b"d", 1),
        Splice::Applied(b"axc".to_vec())
    );
}

#[test]
fn overlapping_occurrences_are_ambiguous() {
    assert_eq!(locate(b"aaa", b"aa"), Hits::Many);
    assert_eq!(locate(b"aab", b"ab"), Hits::One(1));
}
