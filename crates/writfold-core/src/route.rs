//! Reorder whole steps within root instances, preserving fixed history (#110).

fn listed(order: &[usize], source: usize) -> bool {
    let mut i = 0;
    while i < order.len() {
        if order[i] == source {
            return true;
        }
        i += 1;
    }
    false
}

/// `order[destination]` is a zero-based original index. Include every slot,
/// even those fixed by a close or a locked root. Equal length and presence
/// of every index leave no room for repeats. Admission checks change separately.
pub fn permutation(slots: &[(usize, bool)], order: &[usize]) -> bool {
    if slots.len() != order.len() {
        return false;
    }
    let mut i = 0;
    while i < slots.len() {
        if !listed(order, i) {
            return false;
        }
        let source = order[i];
        if source >= slots.len() {
            return false;
        }
        let (root, fixed) = slots[i];
        if slots[source].0 != root {
            return false;
        }
        if fixed && source != i {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::permutation;

    #[test]
    fn permutation_allows_identity_and_local_reorders() {
        assert!(permutation(&[], &[]));
        let slots = [(0, true), (0, false), (0, false), (1, false), (1, false)];
        assert!(permutation(&slots, &[0, 1, 2, 3, 4]));
        assert!(permutation(&slots, &[0, 2, 1, 4, 3]));
    }

    #[test]
    fn permutation_rejects_missing_extra_repeated_and_unknown_steps() {
        let slots = [(0, false); 3];
        assert!(!permutation(&slots, &[0, 1]));
        assert!(!permutation(&slots, &[0, 1, 2, 0]));
        assert!(!permutation(&slots, &[0, 1, 0]));
        assert!(!permutation(&slots, &[3, 1, 0]));
        assert!(!permutation(&slots, &[usize::MAX, 1, 0]));
    }

    #[test]
    fn permutation_keeps_roots_and_fixed_positions() {
        let slots = [(7, false), (7, true), (7, false), (8, false)];
        assert!(permutation(&slots, &[2, 1, 0, 3]));
        assert!(!permutation(&slots, &[1, 0, 2, 3]));
        assert!(!permutation(&slots, &[0, 2, 1, 3]));
        assert!(!permutation(&slots, &[0, 1, 3, 2]));
    }
}
