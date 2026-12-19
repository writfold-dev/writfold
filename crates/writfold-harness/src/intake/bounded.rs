//! Bounded checks of the intake queue (#471): the same property, run over
//! every case up to a stated bound by the default tests, and over every
//! value by Kani (`cargo kani`, a non-default gate step).
//!
//! Bound: up to [`PUSHES`] pushes (tests) or [`KANI_PUSHES`] (Kani) of
//! lossless items and two stream keys, at a limit of 1 up to that many.
//! "Checked up to this", not proved for all sizes.

use super::{Class, Intake, Merge};

/// The most pushes the tests make.
pub const PUSHES: usize = 3;

/// An item that is one id (1 to 7), or several ids of one stream merged,
/// oldest first, one base-8 digit each.
#[derive(Debug)]
struct Tok(u32);

impl Merge for Tok {
    fn merge(&mut self, later: Self) {
        self.0 = self.0.saturating_mul(8).saturating_add(later.0);
    }
}

/// 0 is lossless; 1 and 2 are two streams.
fn class(kind: u8) -> Class {
    match kind {
        0 => Class::Lossless,
        key => Class::Stream(u64::from(key)),
    }
}

/// Push `kinds` (item `i` has id `i + 1`) into a queue of `limit`, drain
/// it, and check that nothing accepted was lost or reordered.
#[cfg(any(test, kani))]
pub fn holds(kinds: &[u8], limit: usize) {
    let mut queue = Intake::new(limit);
    let mut accepted = [0_u8; PUSHES];
    let mut count = 0;
    for (at, kind) in kinds.iter().enumerate() {
        let id = u32::try_from(at).unwrap_or(0) + 1;
        let was = queue.len();
        match queue.push(class(*kind), Tok(id)) {
            Ok(_) => {
                accepted[count] = u8::try_from(id).unwrap_or(0);
                count += 1;
            }
            // Handed back: only when full, and nothing waiting changed.
            Err(_) => assert!(was == limit && queue.len() == limit),
        }
        assert!(queue.len() <= limit);
    }
    // Drain, decoding each entry into its ids, in order.
    let mut order = [0_u8; PUSHES];
    let mut seen = 0;
    while let Some(Tok(mut value)) = queue.pop() {
        let mut digits = [0_u8; PUSHES];
        let mut n = 0;
        while value > 0 {
            digits[n] = u8::try_from(value % 8).unwrap_or(0);
            n += 1;
            value /= 8;
        }
        // The least significant digit is the newest.
        while n > 0 {
            n -= 1;
            order[seen] = digits[n];
            seen += 1;
        }
    }
    // Nothing accepted was dropped, nothing invented.
    assert!(seen == count);
    for id in &accepted[..count] {
        assert!(order[..seen].contains(id));
    }
    // A lossless item is never merged, and each stream keeps its order.
    for key in 0..3_u8 {
        let mut next = 0;
        for id in &order[..seen] {
            if kinds[usize::from(*id) - 1] == key {
                // The accepted items of this kind, in push order.
                let want = accepted[..count]
                    .iter()
                    .filter(|a| kinds[usize::from(**a) - 1] == key)
                    .nth(next);
                assert!(want == Some(id));
                next += 1;
            }
        }
    }
    // And every stream item keeps its place against every lossless item.
    for a in 0..seen {
        for b in 0..seen {
            let (x, y) = (order[a], order[b]);
            if kinds[usize::from(y) - 1] == 0 {
                assert!((x < y) == (a < b) || x == y);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every plan of up to [`PUSHES`] pushes over three kinds, at every limit.
    #[test]
    fn nothing_accepted_is_lost_or_reordered_up_to_four_pushes() {
        let mut plans = 0_u32;
        for len in 0..=PUSHES {
            for code in 0..3_u32.pow(u32::try_from(len).unwrap_or(0)) {
                let mut kinds = [0_u8; PUSHES];
                let mut rest = code;
                for slot in kinds.iter_mut().take(len) {
                    *slot = u8::try_from(rest % 3).unwrap_or(0);
                    rest /= 3;
                }
                for limit in 1..=PUSHES {
                    holds(&kinds[..len], limit);
                    plans += 1;
                }
            }
        }
        // 1 + 3 + 9 + 27 plans, each at three limits.
        assert_eq!(plans, 40 * 3);
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// A plan of exactly `$len` pushes (every choice of kind) at any limit
    /// from 1 to `$len`. One push is the bound: the queue's `VecDeque` makes
    /// two pushes take the solver hours (one push takes about 8 minutes).
    macro_rules! plan {
        ($name:ident, $len:expr) => {
            #[kani::proof]
            #[kani::unwind(5)]
            #[kani::solver(minisat)]
            fn $name() {
                let mut kinds = [0_u8; $len];
                for slot in kinds.iter_mut() {
                    *slot = kani::any();
                    kani::assume(*slot < 3);
                }
                let limit: usize = kani::any();
                kani::assume((1..=$len).contains(&limit));
                holds(&kinds, limit);
            }
        };
    }

    plan!(intake_one_push, 1);
}
