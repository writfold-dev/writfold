//! What a crawler does with one seed, as decisions over facts (#408,
//! `proofs/Calculus/Crawl.lean`, docs/rfcs/2026-12-19-crawl-in-the-monorepo.md).
//! No IO and no clock: the crawler reads the clock, the store and the network
//! and hands the facts in. A stored copy is reused by the same expiry rule a
//! citation is judged by, a body is written only to an absent path, a copy
//! keeps the time it was fetched, and a run ends 0 only when every seed was
//! kept or reused.
//!
//! Laws (each a theorem in `Calculus.Crawl`, linked by `*_implements`):
//! - `publish_never_replaces`: only an absent path is written; the same
//!   bytes are kept; other bytes are a conflict and nothing is written.
//! - `kept_names_fetched`: an item reads `Kept` only when its record names
//!   the body fetched and the path holds, or now gets, those bytes.
//! - `cite_resolves_to_fetched`: a kept item whose snapshot is recorded has a
//!   citation that reads fresh at its pin, over the fetched digest.
//! - `reuse_iff_unexpired`: a stored copy is reused exactly when its
//!   `seen` and lifetime have not expired (`verdict::expired`).
//! - `reuse_keeps_seen`: a reused copy reports the time it was fetched.
//! - `offline_never_fetches`: with `offline`, `action` is never `Fetch`.
//! - `exit_zero_iff_whole`: exit `Whole` exactly when every item is kept or
//!   reused.
//!
//! That equal SHA-256 digests mean equal bytes is an assumption (the claims
//! register), never a theorem: the crawler compares digests and hands in the
//! comparison as `record_same` and `Held`.

use crate::verdict::{Lifetime, expired};

/// What to do about a seed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    /// A stored copy has not expired: use it.
    Reuse,
    /// Fetch it.
    Fetch,
    /// Offline, and nothing usable is stored.
    Miss,
}

/// Whether a stored copy of a seen time is within its lifetime at `now`:
/// the citation rule, `now - seen <= ttl`.
pub fn unexpired(seen: i64, life: Lifetime<i64>, now: i64) -> bool {
    match life {
        Lifetime::Immutable => true,
        Lifetime::Never => true,
        Lifetime::Token(ttl) => !expired(now, seen, ttl),
        Lifetime::Default(ttl) => !expired(now, seen, ttl),
    }
}

/// Reuse an unexpired stored copy; else fetch, unless offline.
pub fn action(offline: bool, stored_seen: Option<i64>, life: Lifetime<i64>, now: i64) -> Action {
    let reusable = match stored_seen {
        Some(seen) => unexpired(seen, life, now),
        None => false,
    };
    if reusable {
        Action::Reuse
    } else if offline {
        Action::Miss
    } else {
        Action::Fetch
    }
}

/// What the path a body would be written to holds, against the fetched
/// digest.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Held {
    Absent,
    Same,
    Other,
}

/// What to do with the path.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Publish {
    Write,
    Keep,
    Conflict,
}

/// Create new only: an absent path is written, the same bytes are kept,
/// other bytes are a conflict.
pub fn publish(held: Held) -> Publish {
    match held {
        Held::Absent => Publish::Write,
        Held::Same => Publish::Keep,
        Held::Other => Publish::Conflict,
    }
}

/// The time a seed reports: a reused copy its own, a fetch the run's clock,
/// a miss none.
pub fn seen(act: Action, stored_seen: Option<i64>, now: i64) -> Option<i64> {
    match act {
        Action::Reuse => stored_seen,
        Action::Fetch => Some(now),
        Action::Miss => None,
    }
}

/// How one seed ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    Kept,
    Reused,
    Unavailable,
    Denied,
    Gone,
    NotExamined,
    Error,
}

/// A fetched body's outcome: `record_same` says the record names the fetched
/// digest. It is kept only then, and only when the path was written or
/// already held the same bytes.
pub fn stored(record_same: bool, held: Held) -> Outcome {
    if !record_same {
        return Outcome::Error;
    }
    match publish(held) {
        Publish::Write => Outcome::Kept,
        Publish::Keep => Outcome::Kept,
        Publish::Conflict => Outcome::Error,
    }
}

/// What an origin's `robots.txt` said about a seed's path, read by the
/// crawler (the parsing is its, the answer is handed in): `Allows` and
/// `Forbids` when the file was read and its rules decide the path, `Missing`
/// when the origin has none (a 4xx), `Failed` when it could not be read (a
/// 5xx, a timeout, a refused connection).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Robots {
    Allows,
    Forbids,
    Missing,
    Failed,
}

/// Whether a fetch may go ahead: `None` to go, or the outcome the seed ends
/// with without being fetched. A forbidden path is denied; a `robots.txt`
/// that cannot be read stops the origin for this run, as unavailable.
pub fn robots(r: Robots) -> Option<Outcome> {
    match r {
        Robots::Allows => None,
        Robots::Missing => None,
        Robots::Forbids => Some(Outcome::Denied),
        Robots::Failed => Some(Outcome::Unavailable),
    }
}

/// Follow a redirect only to an origin the config lists, and only within the
/// hop budget: `hops` already followed, at most `max`.
pub fn follow(listed: bool, hops: u32, max: u32) -> bool {
    listed && hops < max
}

/// A body is kept only up to the cap: `len` bytes read, at most `cap`.
pub fn within(len: u64, cap: u64) -> bool {
    len <= cap
}

/// How a run ended: 0, 2 or 3.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Exit {
    Whole,
    Incomplete,
    Error,
}

/// One more seed's outcome folded into the run's exit: an error is final, a
/// seed neither kept nor reused makes the run incomplete.
pub fn worse(acc: Exit, outcome: &Outcome) -> Exit {
    match acc {
        Exit::Error => Exit::Error,
        Exit::Whole | Exit::Incomplete => match outcome {
            Outcome::Error => Exit::Error,
            Outcome::Kept | Outcome::Reused => acc,
            Outcome::Unavailable | Outcome::Denied | Outcome::Gone | Outcome::NotExamined => {
                Exit::Incomplete
            }
        },
    }
}

/// The run's exit: whole, or the worst seed's.
pub fn exit(outcomes: &[Outcome]) -> Exit {
    let mut acc = Exit::Whole;
    let mut i = 0;
    while i < outcomes.len() {
        acc = worse(acc, &outcomes[i]);
        i += 1;
    }
    acc
}

#[cfg(test)]
mod tests;
