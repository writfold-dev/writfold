//! The batch kernel against a literal oracle over short two-letter texts,
//! and the cases the issue names. The theorems in
//! `proofs/Calculus/Splice.lean` hold for every length.
use super::*;
use alloc::vec;

fn ok(before: &[u8], after: &[u8]) -> Replace {
    Replace {
        before: before.to_vec(),
        after: after.to_vec(),
    }
}

/// A batch on a file whose read digest is the file's own.
fn run(text: &[u8], known: &[u8], edits: &[Replace]) -> Edited {
    apply_all(text, known, edits, Some(b"d"), 0, b"d", 0)
}

#[test]
fn replacements_apply_in_order_each_to_what_the_earlier_left() {
    let text = b"a b c\n";
    let all = vec![1; text.len()];
    // The second `before` only exists after the first replacement.
    let got = run(text, &all, &[ok(b"a", b"x y"), ok(b"x y", b"z")]);
    assert_eq!(got, Edited::Applied(b"z b c\n".to_vec(), vec![1; 6]));
    // Uniqueness is judged on what the earlier left: `b` is unique at the
    // start and occurs twice after the first replacement.
    let got = run(b"a b\n", &[1; 4], &[ok(b"a", b"b"), ok(b"b", b"c")]);
    assert_eq!(got, Edited::Refused(Balk::Ambiguous, 1));
}

#[test]
fn one_that_does_not_apply_leaves_the_whole_edit_unapplied() {
    let text = b"one\ntwo\n";
    let all = vec![1; text.len()];
    for (edits, why, at) in [
        (vec![ok(b"one", b"1"), ok(b"nine", b"9")], Balk::Absent, 1),
        (vec![ok(b"o", b"0")], Balk::Ambiguous, 0),
        (vec![ok(b"one", b"1"), ok(b"", b"x")], Balk::Empty, 1),
    ] {
        assert_eq!(run(text, &all, &edits), Edited::Refused(why, at));
    }
    assert_eq!(run(text, &all, &[]), Edited::Refused(Balk::Nothing, 0));
}

#[test]
fn an_occurrence_outside_the_bytes_read_is_refused() {
    let text = b"one\ntwo\nthree\n";
    // Only line 2 was returned.
    let mut known = vec![0; text.len()];
    known[4..8].fill(1);
    assert_eq!(
        run(text, &known, &[ok(b"two", b"2")]),
        Edited::Applied(b"one\n2\nthree\n".to_vec(), {
            let mut k = vec![0; 12];
            k[4..6].fill(1);
            k
        })
    );
    assert_eq!(
        run(text, &known, &[ok(b"three", b"3")]),
        Edited::Refused(Balk::Outside, 0)
    );
    // An occurrence that reaches into an unread line is outside too.
    assert_eq!(
        run(text, &known, &[ok(b"two\nthree", b"x")]),
        Edited::Refused(Balk::Outside, 0)
    );
    // Text a replacement wrote is known: the next one may use it.
    assert!(matches!(
        run(text, &known, &[ok(b"two", b"2 2"), ok(b"2 2", b"4")]),
        Edited::Applied(..)
    ));
}

#[test]
fn a_read_of_other_bytes_or_flags_of_another_length_is_refused() {
    let text = b"a\n";
    let edits = [ok(b"a", b"b")];
    assert_eq!(
        apply_all(text, &[1, 1], &edits, Some(b"d"), 0, b"d", 0),
        Edited::Applied(b"b\n".to_vec(), vec![1, 1])
    );
    assert_eq!(
        apply_all(text, &[1], &edits, Some(b"d"), 0, b"d", 0),
        Edited::Refused(Balk::Stale, 0)
    );
    assert_eq!(
        apply_all(text, &[1, 1], &edits, None, 0, b"d", 0),
        Edited::Refused(Balk::Unread, 0)
    );
    assert_eq!(
        apply_all(text, &[1, 1], &edits, Some(b"d"), 0, b"e", 0),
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

/// The oracle: positions by `starts_with`, flags checked byte by byte.
fn oracle(text: &[u8], known: &[u8], edits: &[(Vec<u8>, Vec<u8>)]) -> Edited {
    let (mut t, mut k) = (text.to_vec(), known.to_vec());
    for (n, (b, a)) in edits.iter().enumerate() {
        if b.is_empty() {
            return Edited::Refused(Balk::Empty, n);
        }
        let hits: Vec<usize> = (0..t.len()).filter(|&i| t[i..].starts_with(b)).collect();
        match hits.as_slice() {
            [] => return Edited::Refused(Balk::Absent, n),
            [i] => {
                if k[*i..*i + b.len()].iter().any(|f| *f != 1) {
                    return Edited::Refused(Balk::Outside, n);
                }
                t.splice(*i..*i + b.len(), a.iter().copied());
                k.splice(*i..*i + b.len(), vec![1; a.len()]);
            }
            _ => return Edited::Refused(Balk::Ambiguous, n),
        }
    }
    Edited::Applied(t, k)
}

#[test]
fn every_short_batch_matches_the_oracle() {
    let pool = words(2);
    let flags = [[1, 1, 1], [1, 0, 1], [0, 0, 0]];
    for text in words(3).iter().filter(|w| w.len() == 3) {
        for known in &flags {
            for (b1, a1) in pool.iter().zip(pool.iter().rev()) {
                for (b2, a2) in pool.iter().zip(pool.iter()) {
                    let owned = [(b1.clone(), a1.clone()), (b2.clone(), a2.clone())];
                    let edits = [ok(b1, a1), ok(b2, a2)];
                    assert_eq!(
                        run(text, known, &edits),
                        oracle(text, known, &owned),
                        "{text:?} {known:?} {owned:?}"
                    );
                }
            }
        }
    }
}
