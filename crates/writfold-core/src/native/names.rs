//! Agent address slugs and unique suffix assignment (#1844,
//! `proofs/Calculus/Names.lean`). Makes the uniqueness premise of
//! `spec/HarnessMailRoute.tla` a theorem: a slug contains neither `/` nor `#`,
//! and [`next_suffix`] picks the smallest suffix `>= 1` absent from the
//! session's already-assigned suffixes (live or ended).

/// Maximum byte length of a slug name.
pub const MAX_SLUG: usize = 64;

/// Whether `bytes` is a valid lowercase ASCII slug (`[a-z0-9][a-z0-9-]*`,
/// length 1..=64): contains neither `/` nor `#` nor whitespace.
#[expect(
    clippy::manual_range_contains,
    reason = "Aeneas extracts plain byte comparisons cleanly"
)]
pub fn is_slug(bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.len() > MAX_SLUG {
        return false;
    }
    let first = bytes[0];
    if !(b'a' <= first && first <= b'z') && !(b'0' <= first && first <= b'9') {
        return false;
    }
    let mut i = 1;
    while i < bytes.len() {
        let b = bytes[i];
        if !(b'a' <= b && b <= b'z') && !(b'0' <= b && b <= b'9') && b != b'-' {
            return false;
        }
        i += 1;
    }
    true
}

/// Whether `cand` appears in `taken`.
pub fn has_suffix(taken: &[u32], cand: u32) -> bool {
    let mut i = 0;
    while i < taken.len() {
        if taken[i] == cand {
            return true;
        }
        i += 1;
    }
    false
}

/// Smallest suffix `>= 1` not present in `taken` (live or ended holders of
/// the same base address). By the pigeonhole principle, at most `taken.len()`
/// increments are needed whenever `taken.len() < u32::MAX`.
pub fn next_suffix(taken: &[u32]) -> u32 {
    let mut cand: u32 = 1;
    let mut step: usize = 0;
    while step < taken.len() {
        if !has_suffix(taken, cand) {
            return cand;
        }
        cand = cand.saturating_add(1);
        step += 1;
    }
    cand
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_forbids_separators_empty_and_overlong() {
        assert!(is_slug(b"reviewer"));
        assert!(is_slug(b"a-1"));
        assert!(!is_slug(b""));
        assert!(!is_slug(b"-bad"));
        assert!(!is_slug(b"a/b"));
        assert!(!is_slug(b"a#2"));
        assert!(!is_slug(b"Upper"));
        assert!(!is_slug(&[b'a'; 65]));
        assert!(is_slug(&[b'a'; 64]));
    }

    #[test]
    fn next_suffix_is_always_positive_and_fresh() {
        assert_eq!(next_suffix(&[]), 1);
        assert_eq!(next_suffix(&[1]), 2);
        assert_eq!(next_suffix(&[1, 2, 3]), 4);
        assert_eq!(next_suffix(&[2, 3]), 1);
        assert_eq!(next_suffix(&[1, 3]), 2);
    }
}
