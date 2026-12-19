//! Where mail goes and what becomes of it when its recipient ends (#528,
//! `proofs/Calculus/Mail.lean`). An address is the path the host assigned
//! to an agent; the host counts the agents that hold the address a
//! message names, and this answers whether the message is queued. Display
//! names never route. How addresses are assigned, boxes, limits and
//! delivery at the next request are the host's (tested, and modelled in
//! `spec/HarnessMail.tla`).
//!
//! Laws (each a theorem in `Calculus.Mail`, linked by `route_implements`
//! and `at_end_implements`):
//! - `route_exact`: mail is queued exactly when one live agent holds the
//!   address.
//! - `ambiguous_refused`: an address two live agents hold is refused.
//! - `ended_bounces`: an address only a finished agent held is refused to
//!   the sender, never queued.
//! - `unknown_refused`: an address nobody held is refused.
//! - `bounce_on_end`: mail still waiting when its recipient's turn ends
//!   is all bounced to its senders and none is kept.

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

/// What becomes of mail still waiting when its recipient's turn ends:
/// how many messages bounce to their senders, and how many are kept.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Settled {
    pub bounced: u32,
    pub kept: u32,
}

/// All of it bounces; none is kept.
pub fn at_end(waiting: u32) -> Settled {
    Settled {
        bounced: waiting,
        kept: 0,
    }
}

#[cfg(test)]
mod tests;
