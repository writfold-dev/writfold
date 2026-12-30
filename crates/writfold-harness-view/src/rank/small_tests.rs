//! Exhaustive small-case check from `match_draft.rs` (#1688): every hay of up
//! to 4 characters against every needle of up to 3, over an alphabet whose
//! UTF-8 encodings share bytes (`é` C3 A9, `í` C3 AD, `中` E4 B8 AD, `😀` 4
//! bytes, `a`, `A`, `/`) — 725,459 pairs checked against the shipped byte
//! matcher functions.
use super::*;

/// The same questions asked of characters, with no bytes in sight.
mod plain {
    pub fn fold(c: char) -> char {
        c.to_ascii_lowercase()
    }
    pub fn sub(n: &[char], hay: &[char]) -> bool {
        let mut at = 0;
        n.iter()
            .all(|c| match hay[at..].iter().position(|h| fold(*h) == *c) {
                Some(found) => {
                    at += found + 1;
                    true
                }
                None => false,
            })
    }
    pub fn pre(n: &[char], hay: &[char]) -> bool {
        hay.len() >= n.len() && n.iter().zip(hay).all(|(c, h)| fold(*h) == *c)
    }
    pub fn run(n: &[char], hay: &[char]) -> bool {
        (0..=hay.len()).any(|at| pre(n, &hay[at..]))
    }
}

fn strings(alphabet: &[char], most: usize) -> Vec<Vec<char>> {
    let mut all = vec![Vec::new()];
    let mut last = vec![Vec::new()];
    for _ in 0..most {
        let mut next = Vec::new();
        for held in &last {
            for c in alphabet {
                let mut longer: Vec<char> = held.clone();
                longer.push(*c);
                next.push(longer);
            }
        }
        all.extend(next.iter().cloned());
        last = next;
    }
    all
}

fn check_classes(
    hay: &[char],
    text: &str,
    name: usize,
    name_chars: usize,
    needle: &[char],
    wanted: &str,
    out: &mut Vec<(usize, usize)>,
) -> Result<(u64, u64), String> {
    let (raw, n) = (text.as_bytes(), wanted.as_bytes());
    let fail = |what: &str| Err(format!("{what}: hay {text:?}, needle {wanted:?}"));
    let (mut matched, mut ranges) = (0_u64, 0_u64);
    for runs in [false, true] {
        let (found, passes) = bytes::class_passes(raw, name, n, runs);
        if passes > bytes::MAX_PASSES_PER_CANDIDATE {
            return fail("K4 passes > 5");
        }
        let Some(found) = found else {
            continue;
        };
        matched += 1;
        let tail = &hay[name_chars..];
        let exact = tail.len() == needle.len() && plain::pre(needle, tail);
        if (found == Class::Exact) != exact {
            return fail("exact");
        }
        if (found == Class::Prefix) != (!exact && plain::pre(needle, tail)) {
            return fail("first");
        }
        if runs && found > Class::PathRun {
            return fail("run only");
        }
        if found == Class::PathPrefix && !plain::pre(needle, hay) {
            return fail("path start");
        }
        if found == Class::PathRun && plain::pre(needle, hay) {
            return fail("inside and at start");
        }
        bytes::marks_bytes(raw, name, n, found, out);
        let mut held = String::new();
        let mut last = 0;
        for &(a, b) in out.iter() {
            ranges += 1;
            if a < last || a >= b || !text.is_char_boundary(a) || !text.is_char_boundary(b) {
                return fail("mark off character");
            }
            held.push_str(&text[a..b]);
            last = b;
        }
        if !needle.is_empty() && held.to_ascii_lowercase() != wanted {
            return fail("marks != needle");
        }
    }
    Ok((matched, ranges))
}

#[test]
fn exhaustive_small_cases_match_character_reference() -> Result<(), String> {
    let alphabet = ['a', 'A', '/', 'é', 'í', '中', '😀'];
    let hays = strings(&alphabet, 4);
    let needles: Vec<Vec<char>> = strings(&alphabet, 3)
        .into_iter()
        .filter(|n| n.iter().all(|c| !c.is_ascii_uppercase()))
        .collect();
    let (mut pairs, mut matched, mut ranges) = (0_u64, 0_u64, 0_u64);
    let mut out = Vec::new();
    for hay in &hays {
        let text: String = hay.iter().collect();
        let raw = text.as_bytes();
        let name = bytes::name_at(raw);
        let name_chars = text[..name].chars().count();
        for needle in &needles {
            pairs += 1;
            let wanted: String = needle.iter().collect();
            let n = wanted.as_bytes();
            assert_eq!(bytes::in_order(raw, n), plain::sub(needle, hay));
            assert_eq!(bytes::run_at(raw, n).is_some(), plain::run(needle, hay));
            assert_eq!(bytes::here(raw, 0, n), plain::pre(needle, hay));
            if bytes::in_order(raw, n) {
                assert_eq!(bytes::set_of(n) & !bytes::set_of(raw), 0);
                if needle.len() > 1 {
                    let shorter: String = needle[..needle.len() - 1].iter().collect();
                    assert!(bytes::in_order(raw, shorter.as_bytes()));
                }
            }
            let (m, r) = check_classes(hay, &text, name, name_chars, needle, &wanted, &mut out)?;
            matched += m;
            ranges += r;
        }
    }
    assert_eq!((pairs, matched, ranges), (725_459, 55_626, 57_934));
    Ok(())
}

#[test]
fn unicode_same_length_folding_preserves_byte_offsets() {
    // É (2 bytes) -> é (2 bytes): matches and marks exact bytes in original.
    assert_eq!(class("é/Éa.rs", "éa"), Some(Class::Prefix));
    assert_eq!(marks("é/Éa.rs", "éa"), vec![(3, 6)]);
    // Kelvin sign (3 bytes) and dotted capital I (2 bytes) change byte length
    // under Unicode lowercase, so RFC decision 2 keeps them as written.
    let mut folded = Vec::new();
    bytes::fold_into("K/İ/É", &mut folded);
    assert_eq!(folded.len(), "K/İ/É".len());
    assert_eq!(std::str::from_utf8(&folded).ok(), Some("K/İ/é"));
    assert_eq!(class("src/K.rs", "k"), None);
    assert_eq!(class("src/K.rs", "K"), Some(Class::Prefix));
    // Store keeps original case while matching on folded bytes and bitmask.
    let store = Store::of(&["é/Éa.rs".to_owned(), "src/README.md".to_owned()]);
    let mut matcher = Matcher::new();
    matcher.prepare(&store);
    assert_eq!(matcher.key(&store, "éa", false, true), 1);
    let rows: Vec<&str> = matcher.rows(&store).collect();
    assert_eq!(rows, vec!["é/Éa.rs"]);
}
