//! Where mail goes and the two-step mail queue (#528, #1844,
//! `proofs/Calculus/Mail.lean`). An address is the path the host assigned
//! to an agent; the host counts the agents that hold the address a
//! message names, and [`route`] answers whether the message is queued.
//! The box has two steps: a request takes what waits (`can_take`) into
//! held slots for `mail-deliver`, and `partition_held` delivers what
//! passed and returns the rest; `close_box` returns both held and waiting
//! messages when the recipient ends for good (`box_sound`, replacing the
//! trivial `at_end`).
//!
//! Laws (each a theorem in `Calculus.Mail`, linked by `*_implements`):
//! - `route_exact`, `ambiguous_refused`, `ended_bounces`, `unknown_refused`
//! - `box_sound`, `delivered_in_order`, `closed_empties`, `accept_send_iff`, `can_take_iff`

use alloc::vec::Vec;

/// The answer to one message.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Route {
    /// Exactly one live agent holds the address: queue it.
    Queue,
    /// Nobody holds the address.
    Unknown,
    /// More than one live agent holds the address.
    Ambiguous,
    /// Only agents whose turn has ended held it.
    Ended,
}

/// Where a message goes, given how many live and how many ended agents
/// hold the address it names.
pub fn route(live: u32, ended: u32) -> Route {
    if live == 1 {
        Route::Queue
    } else if live > 1 {
        Route::Ambiguous
    } else if ended > 0 {
        Route::Ended
    } else {
        Route::Unknown
    }
}

/// Whether an open box under `bound` accepts one more waiting message (#1844).
pub fn accept_send(open: bool, waiting_len: usize, bound: usize) -> bool {
    open && waiting_len < bound
}

/// Whether a request may take waiting messages into held slots: only when
/// no previous batch is still held for `mail-deliver` (#1844).
pub fn can_take(held_len: usize) -> bool {
    held_len == 0
}

/// Partition `held` messages by their `mail-deliver` verdicts (`pass`):
/// messages that passed go to `delivered`, the rest to `returned`, each
/// keeping acceptance order (#1844).
pub fn partition_held(held: &[u32], pass: &[bool]) -> (Vec<u32>, Vec<u32>) {
    let mut delivered = Vec::new();
    let mut returned = Vec::new();
    let mut i = 0;
    while i < held.len() {
        let ok = if i < pass.len() { pass[i] } else { false };
        if ok {
            delivered.push(held[i]);
        } else {
            returned.push(held[i]);
        }
        i += 1;
    }
    (delivered, returned)
}

/// Closing an agent's box for good returns every held message awaiting
/// delivery followed by every waiting message, in order, keeping none (#1844).
pub fn close_box(held: &[u32], waiting: &[u32]) -> Vec<u32> {
    let mut returned = Vec::new();
    let mut i = 0;
    while i < held.len() {
        returned.push(held[i]);
        i += 1;
    }
    let mut j = 0;
    while j < waiting.len() {
        returned.push(waiting[j]);
        j += 1;
    }
    returned
}

#[cfg(test)]
mod tests;
