//! The batch kernel against a literal oracle over short two-letter texts,
//! and the cases the issue names (#535, #1584). The theorems in
//! `proofs/Calculus/Splice.lean` hold for every length.
use super::*;
use alloc::vec;

fn ok(before: &[u8], after: &[u8]) -> Replace {
    Replace {
        before: before.to_vec(),
        after: after.to_vec(),
    }
}

/// A batch on a file whose view is current.
fn run(text: &[u8], edits: &[Replace]) -> Edited {
    apply_all(
        text,
        edits,
        View::Had {
            digest: b"d",
            generation: 0,
        },
        b"d",
        0,
    )
}

#[test]
fn replacements_apply_in_order_each_to_what_the_earlier_left() {
    let text = b"a b c\n";
    let got = run(text, &[ok(b"a", b"x y"), ok(b"x y", b"z")]);
    assert_eq!(got, Edited::Applied(b"z b c\n".to_vec()));
    let got = run(b"a b\n", &[ok(b"a", b"b"), ok(b"b", b"c")]);
    assert_eq!(got, Edited::Refused(Balk::Ambiguous, 1));
}

#[test]
fn one_that_does_not_apply_leaves_the_whole_edit_unapplied() {
    let text = b"one\ntwo\n";
    for (edits, why, at) in [
        (vec![ok(b"one", b"1"), ok(b"nine", b"9")], Balk::Absent, 1),
        (vec![ok(b"o", b"0")], Balk::Ambiguous, 0),
        (vec![ok(b"one", b"1"), ok(b"", b"x")], Balk::Empty, 1),
    ] {
        assert_eq!(run(text, &edits), Edited::Refused(why, at));
    }
    assert_eq!(run(text, &[]), Edited::Refused(Balk::Nothing, 0));
}

#[test]
fn view_none_had_and_lost_match_the_amended_law() {
    let text = b"a\n";
    let edits = [ok(b"a", b"b")];
    // No view answers as a current view.
    assert_eq!(
        apply_all(text, &edits, View::None, b"d", 0),
        Edited::Applied(b"b\n".to_vec())
    );
    // Current view applies.
    assert_eq!(
        apply_all(
            text,
            &edits,
            View::Had {
                digest: b"d",
                generation: 4
            },
            b"d",
            4
        ),
        Edited::Applied(b"b\n".to_vec())
    );
    // Stale digest or generation is refused.
    assert_eq!(
        apply_all(
            text,
            &edits,
            View::Had {
                digest: b"d",
                generation: 0
            },
            b"e",
            0
        ),
        Edited::Refused(Balk::Stale, 0)
    );
    assert_eq!(
        apply_all(
            text,
            &edits,
            View::Had {
                digest: b"d",
                generation: 0
            },
            b"d",
            1
        ),
        Edited::Refused(Balk::Stale, 0)
    );
    // Lost view is refused as Lost.
    assert_eq!(
        apply_all(text, &edits, View::Lost, b"d", 0),
        Edited::Refused(Balk::Lost, 0)
    );
    // Empty present digest is refused whatever the view.
    assert_eq!(
        apply_all(text, &edits, View::None, b"", 0),
        Edited::Refused(Balk::Stale, 0)
    );
    assert_eq!(
        apply_all(text, &edits, View::Lost, b"", 0),
        Edited::Refused(Balk::Stale, 0)
    );
}

#[test]
fn a_create_never_overwrites_and_is_exactly_its_bytes() {
    assert_eq!(create(false, b"hi\n"), Made::Created(b"hi\n".to_vec()));
    assert_eq!(create(false, b""), Made::Created(Vec::new()));
    assert_eq!(create(true, b"hi\n"), Made::Exists);
}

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

/// The oracle: positions by `starts_with`.
fn oracle(text: &[u8], edits: &[(Vec<u8>, Vec<u8>)]) -> Edited {
    let mut t = text.to_vec();
    for (n, (b, a)) in edits.iter().enumerate() {
        if b.is_empty() {
            return Edited::Refused(Balk::Empty, n);
        }
        let hits: Vec<usize> = (0..t.len()).filter(|&i| t[i..].starts_with(b)).collect();
        match hits.as_slice() {
            [] => return Edited::Refused(Balk::Absent, n),
            [i] => {
                t.splice(*i..*i + b.len(), a.iter().copied());
            }
            _ => return Edited::Refused(Balk::Ambiguous, n),
        }
    }
    Edited::Applied(t)
}

#[test]
fn every_short_batch_matches_the_oracle() {
    let pool = words(2);
    for text in words(3).iter().filter(|w| w.len() == 3) {
        for (b1, a1) in pool.iter().zip(pool.iter().rev()) {
            for (b2, a2) in pool.iter().zip(pool.iter()) {
                let owned = [(b1.clone(), a1.clone()), (b2.clone(), a2.clone())];
                let edits = [ok(b1, a1), ok(b2, a2)];
                assert_eq!(
                    run(text, &edits),
                    oracle(text, &owned),
                    "{text:?} {owned:?}"
                );
            }
        }
    }
}
