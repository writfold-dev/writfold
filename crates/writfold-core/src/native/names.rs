//! Agent address slugs, unique suffix assignment, and the tree relation for
//! mail and reading (#1838, #1844, `proofs/Calculus/Names.lean`).
//!
//! Makes the uniqueness premise of `spec/HarnessMailRoute.tla` a theorem: a
//! valid slug is 1..=32 bytes `[a-z][a-z0-9-]*` (containing neither `/` nor
//! `#`), [`next_suffix`] picks the smallest suffix `>= 1` absent from ALL
//! already-assigned holders under that parent (live and ended), and
//! [`can_write`] / [`read_access`] enforce the tree relation.

/// Maximum byte length of a slug name.
pub const MAX_SLUG: usize = 32;

/// One already-assigned agent under the same parent and base slug: its suffix
/// (`1` for bare `name`, `2` for `name#2`, ...) and whether it is still live.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Holder {
    pub suffix: u32,
    pub live: bool,
}

/// What a reader may read of a target agent (#1838).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReadAccess {
    /// Full transcript (the person, or the target's owner).
    Transcript,
    /// Final result/report only (a sibling of the target).
    ResultOnly,
    /// Outside the tree relation: answered as one that does not exist.
    Denied,
}

/// Whether `bytes` is a valid lowercase ASCII slug (`[a-z][a-z0-9-]*`,
/// length 1..=32): starts with a lowercase letter and contains neither `/`
/// nor `#` nor whitespace.
#[expect(
    clippy::manual_range_contains,
    reason = "Aeneas extracts plain byte comparisons cleanly"
)]
pub fn is_slug(bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.len() > MAX_SLUG {
        return false;
    }
    let first = bytes[0];
    if !(b'a' <= first && first <= b'z') {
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

/// Whether `cand` appears among `holders` (both live and ended agents).
pub fn has_suffix(holders: &[Holder], cand: u32) -> bool {
    let mut i = 0;
    while i < holders.len() {
        if holders[i].suffix == cand {
            return true;
        }
        i += 1;
    }
    false
}

/// Smallest suffix `>= 1` not present in `holders` (live or ended holders of
/// the same base address). By the pigeonhole principle, at most `holders.len()`
/// increments are needed whenever `holders.len() < u32::MAX`.
pub fn next_suffix(holders: &[Holder]) -> u32 {
    let mut cand: u32 = 1;
    let mut step: usize = 0;
    while step < holders.len() {
        if !has_suffix(holders, cand) {
            return cand;
        }
        cand = cand.saturating_add(1);
        step += 1;
    }
    cand
}

/// Whether `sender` may write mail to `target` (#1838): the person may write
/// to any agent; an agent may write to its owner, to what it owns, or to its
/// siblings, and to no one else.
pub fn can_write(
    is_operator: bool,
    sender: u32,
    sender_parent: Option<u32>,
    target: u32,
    target_parent: Option<u32>,
) -> bool {
    if is_operator {
        return true;
    }
    if sender == target {
        return false;
    }
    let to_owner = match sender_parent {
        Some(p) => p == target,
        None => false,
    };
    let to_owned = match target_parent {
        Some(p) => p == sender,
        None => false,
    };
    let to_sibling = match (sender_parent, target_parent) {
        (Some(sp), Some(tp)) => sp == tp,
        _ => false,
    };
    to_owner || to_owned || to_sibling
}

/// What `reader` may read of `target` (#1838): the person reads any
/// transcript; an agent reads the transcript of what it owns and the result
/// of its siblings; anything outside the relation is denied.
pub fn read_access(
    is_operator: bool,
    reader: u32,
    reader_parent: Option<u32>,
    target: u32,
    target_parent: Option<u32>,
) -> ReadAccess {
    if is_operator {
        return ReadAccess::Transcript;
    }
    if reader == target {
        return ReadAccess::Denied;
    }
    let owns = match target_parent {
        Some(p) => p == reader,
        None => false,
    };
    if owns {
        return ReadAccess::Transcript;
    }
    let sibling = match (reader_parent, target_parent) {
        (Some(rp), Some(tp)) => rp == tp,
        _ => false,
    };
    if sibling {
        return ReadAccess::ResultOnly;
    }
    ReadAccess::Denied
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(suffix: u32, live: bool) -> Holder {
        Holder { suffix, live }
    }

    #[test]
    fn slug_requires_letter_first_bounds_and_forbids_separators() {
        assert!(is_slug(b"reviewer"));
        assert!(is_slug(b"a-1"));
        assert!(is_slug(&[b'a'; 32]));
        assert!(!is_slug(b""));
        assert!(!is_slug(b"0abc"));
        assert!(!is_slug(b"-bad"));
        assert!(!is_slug(b"a/b"));
        assert!(!is_slug(b"a#2"));
        assert!(!is_slug(b"Upper"));
        assert!(!is_slug(b"a_b"));
        assert!(!is_slug(&[b'a'; 33]));
    }

    #[test]
    fn next_suffix_counts_both_live_and_ended_holders() {
        assert_eq!(next_suffix(&[]), 1);
        assert_eq!(next_suffix(&[h(1, true)]), 2);
        assert_eq!(next_suffix(&[h(1, false)]), 2);
        assert_eq!(next_suffix(&[h(1, false), h(2, true), h(3, false)]), 4);
        assert_eq!(next_suffix(&[h(2, false), h(3, true)]), 1);
        assert_eq!(next_suffix(&[h(1, true), h(3, false)]), 2);
    }

    #[test]
    fn tree_relation_controls_write_and_read() {
        // Tree: main(0, None) -> c0(1, Some(0)), c1(2, Some(0)); c1 -> g1(3, Some(2)).
        // Operator writes and reads anyone.
        assert!(can_write(true, 99, None, 3, Some(2)));
        assert_eq!(
            read_access(true, 99, None, 3, Some(2)),
            ReadAccess::Transcript
        );

        // Owner <-> owned.
        assert!(can_write(false, 0, None, 1, Some(0)));
        assert!(can_write(false, 1, Some(0), 0, None));
        assert_eq!(
            read_access(false, 0, None, 1, Some(0)),
            ReadAccess::Transcript
        );
        assert_eq!(read_access(false, 1, Some(0), 0, None), ReadAccess::Denied);

        // Siblings.
        assert!(can_write(false, 1, Some(0), 2, Some(0)));
        assert_eq!(
            read_access(false, 1, Some(0), 2, Some(0)),
            ReadAccess::ResultOnly
        );

        // Niece / uncle / grandparent / self: all denied.
        assert!(!can_write(false, 1, Some(0), 3, Some(2)));
        assert!(!can_write(false, 3, Some(2), 1, Some(0)));
        assert!(!can_write(false, 0, None, 3, Some(2)));
        assert!(!can_write(false, 1, Some(0), 1, Some(0)));
        assert_eq!(
            read_access(false, 1, Some(0), 3, Some(2)),
            ReadAccess::Denied
        );
        assert_eq!(
            read_access(false, 3, Some(2), 1, Some(0)),
            ReadAccess::Denied
        );
        assert_eq!(read_access(false, 0, None, 3, Some(2)), ReadAccess::Denied);
        assert_eq!(
            read_access(false, 1, Some(0), 1, Some(0)),
            ReadAccess::Denied
        );
    }
}
