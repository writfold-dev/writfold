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
    Confirmed,
    Withheld,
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
/// seed neither kept, reused nor confirmed makes the run incomplete.
pub fn worse(acc: Exit, outcome: &Outcome) -> Exit {
    match acc {
        Exit::Error => Exit::Error,
        Exit::Whole | Exit::Incomplete => match outcome {
            Outcome::Error => Exit::Error,
            Outcome::Kept | Outcome::Reused | Outcome::Confirmed => acc,
            Outcome::Withheld
            | Outcome::Unavailable
            | Outcome::Denied
            | Outcome::Gone
            | Outcome::NotExamined => Exit::Incomplete,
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

/// The item was read from its source, or a stored copy stands for it (#1619).
pub fn examined(outcome: &Outcome) -> bool {
    matches!(
        outcome,
        Outcome::Kept | Outcome::Reused | Outcome::Confirmed | Outcome::Withheld
    )
}

/// The outcome says a copy is in the store (#1619).
pub fn copies(outcome: &Outcome) -> bool {
    matches!(
        outcome,
        Outcome::Kept | Outcome::Reused | Outcome::Confirmed
    )
}

/// One row of a crawl report with what the check read about it (#1619).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Item {
    pub key: u64,
    pub outcome: Outcome,
    /// A committed record beside the file names the row's digest and key.
    pub named: bool,
    /// The committed file's bytes hash to that digest.
    pub bytes: bool,
    /// The row's time is a record's time, not after the check's clock, and
    /// for a fetch or a confirmation lies inside the run.
    pub dated: bool,
    /// At the check's clock the copy is within the lifetime the KB declares
    /// for its kind (`unexpired`).
    pub fresh: bool,
    /// The locator and the record hold nothing a record may never hold.
    pub bare: bool,
}

/// A row says nothing the store does not bear out (#1619).
pub fn sound(item: &Item) -> bool {
    item.bare && (!copies(&item.outcome) || (item.named && item.bytes && item.dated))
}

/// A row counts toward a whole report: examined, a copy only while fresh,
/// a withheld body only where the gate allows one (#1619).
pub fn counts(may: bool, item: &Item) -> bool {
    examined(&item.outcome)
        && (!copies(&item.outcome) || item.fresh)
        && (!matches!(item.outcome, Outcome::Withheld) || may)
}

/// Whether `items[start..]` holds a row for `key` (#1619).
pub fn has_key_from(items: &[Item], start: usize, key: u64) -> bool {
    let mut j = start;
    while j < items.len() {
        if items[j].key == key {
            return true;
        }
        j += 1;
    }
    false
}

/// Whether two rows in `items` carry the same key (#1619).
pub fn has_dup_key(items: &[Item]) -> bool {
    let mut i = 0;
    while i < items.len() {
        if has_key_from(items, i + 1, items[i].key) {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether `items` holds a row for `key` (#1619).
pub fn has_key(items: &[Item], key: u64) -> bool {
    has_key_from(items, 0, key)
}

/// Why a crawl run ended (#1619).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stop {
    Done,
    Budget,
    Cut,
}

/// What a crawl report amounts to (#1619).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Verdict {
    Whole,
    Incomplete,
    Gone,
    Violated,
    Error,
}

/// A row is unsound or in error, or a key has two rows (#1619).
pub fn broken(items: &[Item]) -> bool {
    if has_dup_key(items) {
        return true;
    }
    let mut i = 0;
    while i < items.len() {
        if !sound(&items[i]) || matches!(items[i].outcome, Outcome::Error) {
            return true;
        }
        i += 1;
    }
    false
}

/// Some source said the item is not there (#1619).
pub fn any_gone(items: &[Item]) -> bool {
    let mut i = 0;
    while i < items.len() {
        if matches!(items[i].outcome, Outcome::Gone) {
            return true;
        }
        i += 1;
    }
    false
}

/// The run-level facts of a crawl report (#1619).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReportFacts {
    /// The gate allows a withheld body. Not the tool's.
    pub may: bool,
    /// How many keys the run knew of and did not take up.
    pub left: u64,
    pub stop: Stop,
    /// Findings the tool says must fail.
    pub blocking: u64,
    /// The verdict the tool wrote.
    pub claimed: Verdict,
    /// The report is the one the check was to read: every name in its folder
    /// begins with a time, and the chosen report's `started` is its name's.
    pub titled: bool,
}

/// Whether every key in `owed` has a row in `items` (#1619).
pub fn all_owed_present(owed: &[u64], items: &[Item]) -> bool {
    let mut i = 0;
    while i < owed.len() {
        if !has_key(items, owed[i]) {
            return false;
        }
        i += 1;
    }
    true
}

/// Whether every row in `items` counts toward a whole report (#1619).
pub fn all_count(may: bool, items: &[Item]) -> bool {
    let mut j = 0;
    while j < items.len() {
        if !counts(may, &items[j]) {
            return false;
        }
        j += 1;
    }
    true
}

/// The run ended by itself and left nothing; the owed list is not empty and
/// each of its keys has a row; every row counts (#1619).
pub fn complete(owed: &[u64], items: &[Item], facts: &ReportFacts) -> bool {
    if !matches!(facts.stop, Stop::Done) || facts.left != 0 || owed.is_empty() {
        return false;
    }
    all_owed_present(owed, items) && all_count(facts.may, items)
}

/// The verdict, from the list, the report and the store, never from the claim (#1619).
pub fn derive(owed: &[u64], items: &[Item], facts: &ReportFacts) -> Verdict {
    if !facts.titled || broken(items) {
        Verdict::Error
    } else if facts.blocking > 0 {
        Verdict::Violated
    } else if any_gone(items) {
        Verdict::Gone
    } else if complete(owed, items, facts) {
        Verdict::Whole
    } else {
        Verdict::Incomplete
    }
}

/// What a gate reads from a crawl report (#1619).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Gate {
    Pass,
    Unknown,
    Fail,
}

/// A gate passes only a whole report that also says it is whole. A source
/// that is gone fails: a second run changes nothing (#1619).
pub fn gate(owed: &[u64], items: &[Item], facts: &ReportFacts) -> Gate {
    match derive(owed, items, facts) {
        Verdict::Error | Verdict::Violated | Verdict::Gone => Gate::Fail,
        Verdict::Incomplete => Gate::Unknown,
        Verdict::Whole => {
            if matches!(facts.claimed, Verdict::Whole) {
                Gate::Pass
            } else {
                Gate::Unknown
            }
        }
    }
}

/// What the source answered about a copy already stored (#1619).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Contact {
    /// The source was not asked: the copy is within its lifetime.
    None,
    /// A 304. `same`: the validator sent is the stored one and came back.
    NotModified(bool),
    /// A 200. `same`: the body's digest is the stored copy's.
    Body(bool),
}

/// The source said the stored bytes are still its bytes (#1619).
pub fn confirms(contact: Contact) -> bool {
    match contact {
        Contact::None => false,
        Contact::NotModified(same) => same,
        Contact::Body(same) => same,
    }
}

/// How the item ends after contacting (or not contacting) the source (#1619).
pub fn after(contact: Contact) -> Outcome {
    match contact {
        Contact::None => Outcome::Reused,
        Contact::NotModified(true) => Outcome::Confirmed,
        Contact::NotModified(false) => Outcome::Error,
        Contact::Body(true) => Outcome::Confirmed,
        Contact::Body(false) => Outcome::Kept,
    }
}

/// The time the stored copy reports after the run (#1619).
pub fn seen_after(stored: i64, contact: Contact, now: i64) -> i64 {
    if confirms(contact) { now } else { stored }
}

/// The time the row of this run reports (#1619).
pub fn row_seen(stored: i64, contact: Contact, now: i64) -> Option<i64> {
    match contact {
        Contact::None => Some(stored),
        Contact::NotModified(true) => Some(now),
        Contact::NotModified(false) => None,
        Contact::Body(_) => Some(now),
    }
}

#[cfg(test)]
mod tests;
