//! The operator queue (#546, `proofs/Calculus/Asked.lean`). The engine holds
//! one queue of requests to the operator; the request in front is the one
//! shown. These kernels decide where a request goes, which answer takes a
//! request and whose requests an agent's end withdraws; the engine keeps
//! the queue itself.
//!
//! Laws (each a theorem in `Calculus.Asked`, linked by `*_implements`):
//! - `answer_needs_front`: an answer takes a request only if it names the
//!   first in the queue; otherwise the queue is unchanged.
//! - `front_is_stable`: raising onto a non-empty queue leaves its first
//!   request first.
//! - `answered_in_queue_order`: in every trace, the requests taken by an
//!   answer are in the order they were raised.
//! - `one_answer`: a request is taken at most once; identities are never
//!   reused.
//! - `withdraw_only_theirs`: withdrawing removes exactly one agent's
//!   requests and keeps the order of the rest.

/// Whether an answer naming `id` takes the request in front (`front`, the
/// first in the queue, or none when it is empty).
pub fn takes(front: Option<u64>, id: u64) -> bool {
    match front {
        Some(first) => first == id,
        None => false,
    }
}

/// Where a request raised onto a queue of `len` requests goes: at the back.
pub fn raise_at(len: usize) -> usize {
    len
}

/// Whether a request of agent `owner` stays when agent `agent` ends.
pub fn keeps(owner: u64, agent: u64) -> bool {
    owner != agent
}

#[cfg(test)]
mod tests {
    use super::{keeps, raise_at, takes};

    #[test]
    fn only_the_front_is_taken() {
        assert!(takes(Some(3), 3));
        assert!(!takes(Some(3), 4));
        assert!(!takes(None, 3));
    }

    #[test]
    fn a_request_goes_to_the_back() {
        for len in [0, 1, 7] {
            assert_eq!(raise_at(len), len);
        }
    }

    #[test]
    fn an_agents_end_withdraws_only_its_requests() {
        assert!(!keeps(1, 1));
        assert!(keeps(2, 1));
    }
}
