//! One unit per member of a listing (#375, RFC
//! 2026-12-04-units-per-member): the unit rule `units = "each"` of a
//! generated checklist. [`each`] lists every member once, in order, so
//! every member a source listed is owed a unit (`Calculus.Enumerates`,
//! `proofs/Calculus/Listing.lean`); refused over
//! [`crate::units::MAX_MEMBERS`], the cap pair units have.
//!
//! Reading the manifest, naming units and their rows are the caller's
//! (tested). In the Charon `start_from` list; `proofs/Writfold/Each.lean`
//! proves it for every input.
use crate::units::MAX_MEMBERS;
use alloc::vec::Vec;

/// Every member `0, 1, …, n - 1`, in order; `None` when `n` is over
/// [`MAX_MEMBERS`].
pub fn each(n: usize) -> Option<Vec<usize>> {
    if n > MAX_MEMBERS {
        return None;
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        out.push(i);
        i += 1;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::each;
    use crate::units::MAX_MEMBERS;
    use alloc::vec;

    #[test]
    fn each_member_once_in_order_within_the_cap() {
        assert_eq!(each(0), Some(vec![]));
        assert_eq!(each(1), Some(vec![0]));
        assert_eq!(each(3), Some(vec![0, 1, 2]));
        assert_eq!(each(MAX_MEMBERS).map(|v| v.len()), Some(MAX_MEMBERS));
        assert_eq!(each(MAX_MEMBERS + 1), None);
    }
}
