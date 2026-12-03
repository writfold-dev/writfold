//! Which open runs a brief lists (#339, law U). Besides the newest run,
//! whose last checkpoint heads the brief, a brief lists the open runs in
//! scope, newest first, up to a limit; the rest are left out and counted
//! in a note that names the verb that lists them. A run is never dropped
//! without being counted: the listed and the left out add up to every
//! open run, and the left out are the oldest ones.
//!
//! The caller orders the open runs (newest activity first, as `runs`) and
//! takes the first [`listed`] of them; the note says [`left`]. Translated
//! and proved (`proofs/Writfold/Brief.lean`); `left` is linked to
//! `Calculus.remainder`. Querying the runs and the rows are tested IO in
//! `writfold-kb` (`crates/writfold/tests/kb_brief_self.rs`).

/// How many of `open` open runs a brief lists, `limit` at most: the
/// newest ones, in the caller's order.
pub fn listed(open: usize, limit: usize) -> usize {
    if open <= limit { open } else { limit }
}

/// How many of `open` open runs a brief leaves out under `limit`: all
/// that [`listed`] did not take, each counted.
pub fn left(open: usize, limit: usize) -> usize {
    open - listed(open, limit)
}

#[cfg(test)]
mod tests {
    use super::{left, listed};

    #[test]
    fn every_open_run_is_listed_or_counted() {
        for open in 0usize..8 {
            for limit in 0usize..8 {
                let shown = listed(open, limit);
                assert!(shown <= limit && shown <= open);
                assert_eq!(shown + left(open, limit), open);
                assert_eq!(left(open, limit) == 0, open <= limit);
            }
        }
        assert_eq!(listed(usize::MAX, 5), 5);
        assert_eq!(left(usize::MAX, 5), usize::MAX - 5);
    }
}
