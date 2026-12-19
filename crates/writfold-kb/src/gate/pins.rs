//! The pins of a recorded look that found nothing (gate-evidence spec,
//! stage 4): it still reads as having found nothing only while every pin
//! holds ([`writfold_core::pin::nothing_found`]).
//!
//! - **Time, from the kind catalog.** The look's `--source` kind's
//!   declaration (`.writfold/sources/KIND.toml`) gives its lifetime: an
//!   immutable kind never ages, a `default_ttl` ages it that long after it
//!   was observed, an undeclared kind (or one with no default) never ages.
//!   The lifetime is chosen by [`writfold_core::verdict::lifetime`] and the
//!   pin by [`writfold_core::pin::timed`], the rule citations age by.
//! - **What it searched.** An optional `searched` citation token, judged
//!   like any citation: fresh holds, expired ages, anything else moved,
//!   unreadable when it is not exactly one token that can be checked.
//!
//! Reading the catalog, the clock and the citation is plumbing; the
//! decisions are the kernel's.
use super::ground::Context;
use crate::error::Result;
use crate::observe::Observation;
use crate::parse::cite::tokens;
use crate::stale::Verdict;
use crate::stale::kinds::{Freshness, Kinds};
use crate::time::{self, Ttl};
use writfold_core::pin::{self, Pin};
use writfold_core::receipt::ReceiptTime;
use writfold_core::verdict::{Lifetime, lifetime};

/// The lifetime `kind`'s declaration gives, or `None` when its default TTL
/// cannot be read. An undeclared kind, or one with no default, is a
/// resolved legacy `Never` (not a failed read).
fn life(kinds: &Kinds, kind: &str) -> Option<Lifetime<i64>> {
    let declared = kinds.get(kind);
    let immutable = declared.is_some_and(|d| d.freshness == Freshness::Immutable);
    let default = declared.and_then(|d| d.default_ttl.as_deref());
    let seconds = match default.map(|t| time::ttl(Some(t))) {
        None | Some(Some(Ttl::Never)) => None,
        Some(Some(Ttl::Seconds(s))) => Some(s),
        Some(None) => return None,
    };
    Some(lifetime(immutable, None, seconds))
}

/// The time pin of a look observed at `observed` with `kind`'s lifetime.
pub fn timed(kinds: &Kinds, kind: &str, observed: &str, now: i64) -> Pin {
    match (life(kinds, kind), time::parse(observed)) {
        (Some(life), Some(at)) => pin::timed(life, at, now),
        _ => Pin::Unreadable,
    }
}

/// The pin of a `searched` token.
fn searched(cx: &Context<'_, '_>, token: &str, path: &str) -> Result<Pin> {
    let found = tokens(token);
    if found.len() != 1 {
        return Ok(Pin::Unreadable);
    }
    let checked = super::ground::verdicts(cx, found, path)?;
    Ok(match checked.as_slice() {
        [one] => match one.verdict {
            Verdict::Fresh => Pin::Held,
            Verdict::Expired => Pin::Aged,
            Verdict::Unverifiable(_) => Pin::Unreadable,
            _ => Pin::Moved,
        },
        _ => Pin::Unreadable,
    })
}

/// Every pin of a look.
pub fn of(cx: &Context<'_, '_>, kinds: &Kinds, o: &Observation, path: &str) -> Result<Vec<Pin>> {
    let mut pins = vec![timed(kinds, &o.source, &o.observed, cx.session.now)];
    if let Some(token) = &o.searched {
        pins.push(searched(cx, token, path)?);
    }
    Ok(pins)
}

/// The standing word of a look that no longer reads as having found
/// nothing: the first pin that does not hold.
pub fn word(pins: &[Pin]) -> &'static str {
    match pins.iter().find(|p| **p != Pin::Held) {
        Some(Pin::Aged) => "aged",
        Some(Pin::Moved) => "searched-moved",
        Some(Pin::Unreadable) => "unreadable",
        Some(Pin::Held) | None => "held",
    }
}

/// What ageing a receipt reads: the kind catalog and the time now.
/// A catalog that cannot be read leaves every ageing receipt
/// unreadable, so it never holds; gates that do not age are unaffected.
pub struct Clock {
    pub kinds: Option<Kinds>,
    pub now: i64,
}

impl Clock {
    pub fn read(session: &crate::session::Session<'_>) -> Clock {
        Clock {
            kinds: crate::stale::kinds::read(&session.ws.root).ok(),
            now: session.now,
        }
    }
}

/// The time facts of one filing recorded at `recorded` under a gate that
/// ages as `ages_as` (#432, #433): the requirement comes from the
/// definition, the lifetime from the judging KB's catalog, the instant from
/// this filing alone and the clock from the judgment. The decision is
/// [`writfold_core::receipt::receipt_time`]; nothing here can omit it.
pub fn time_of(clock: &Clock, ages_as: Option<&str>, recorded: &str) -> ReceiptTime {
    ReceiptTime {
        required: ages_as.is_some(),
        life: ages_as
            .zip(clock.kinds.as_ref())
            .and_then(|(kind, kinds)| life(kinds, kind)),
        recorded: time::parse(recorded),
        now: Some(clock.now),
    }
}

/// Each receipt through the gate kernel
/// ([`writfold_core::gate::premise::evidence`]): about the current
/// definition only when it recorded the declared premise set, and about
/// the present only while its pins hold, its time pin and one per declared
/// premise (#326); `stamps` are their recorded times and `premised` their
/// judged premises, in the same order. With no premise this is
/// [`writfold_core::gate::evidence`] under the time pin, as before.
pub fn evidence(
    recorded: &[writfold_core::gate::Recorded],
    (stamps, premised): (&[&str], &[super::premises::Premised]),
    definition: &super::def::Definition,
    content: &str,
    clock: &Clock,
) -> Vec<writfold_core::gate::Evidence> {
    let ages_as = definition.ages_as.as_deref();
    (recorded.iter().zip(stamps).zip(premised))
        .map(|((rec, at), premises)| {
            let pins: Vec<Pin> = premises.pins().collect();
            writfold_core::receipt::eligible(
                rec,
                definition.digest.as_bytes(),
                content.as_bytes(),
                premises.same_set,
                &pins,
                &time_of(clock, ages_as, at),
                &premises.base.kernel,
            )
        })
        .collect()
}

/// Why a receipt under the current definition is stale, when the reason is
/// not the subject's paths: a `repo:` store that cannot be read here, or a
/// receipt about the present bytes that aged (`ages_as`).
pub fn why(
    definition: &super::def::Definition,
    present: &str,
    r: &super::receipt::Receipt,
) -> Option<String> {
    let patterns = definition.patterns();
    if let Err(crate::error::KbError::Refused(why)) = super::repos::readable(present, &patterns) {
        return Some(why);
    }
    let kind = definition.ages_as.as_ref().filter(|_| present == r.scope)?;
    Some(format!(
        "the receipt aged: this gate ages as {kind} (.writfold/sources/{kind}.toml); recorded {}",
        r.recorded
    ))
}
