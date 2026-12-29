//! The one decision over the statements.
use super::{Act, By, Effect, Name, Said, Scope, Word, bars, far, free_run, number, rank};
use crate::guard::{Decision, combine};
use crate::native::approval::Mode;
use alloc::vec::Vec;

/// Whether `words` are the first words of `name`; never with no word.
fn under(words: &[u64], name: &[u64]) -> bool {
    if words.is_empty() || words.len() > name.len() {
        return false;
    }
    let mut same = true;
    let mut index = 0;
    while index < words.len() {
        if words[index] != name[index] {
            same = false;
        }
        index += 1;
    }
    same
}

/// Whether `name` lies under none of `list`.
fn none_of(list: &[Vec<u64>], name: &[u64]) -> bool {
    let mut none = true;
    let mut index = 0;
    while index < list.len() {
        if under(&list[index], name) {
            none = false;
        }
        index += 1;
    }
    none
}

fn about(act: Option<Act>, of: Act) -> bool {
    match act {
        Some(act) => number(act) == number(of),
        None => true,
    }
}

/// Whether a scope is about this effect.
pub fn covers(scope: &Scope, effect: &Effect) -> bool {
    let reach = rank(far(effect.act, effect.at));
    let named = match &scope.name {
        Name::Any => true,
        Name::Under(words) => under(words, &effect.name),
        Name::But(list) => none_of(list, &effect.name),
    };
    let here = match scope.call {
        Some(call) => call == effect.call,
        None => true,
    };
    about(scope.act, effect.act)
        && rank(scope.lo) <= reach
        && reach <= rank(scope.hi)
        && here
        && named
}

/// Where a statement stands against another: the stronger decides.
/// A `no` dominates (6); an answer to that exact call or mode `open` (5)
/// beats a parent's question (4), which beats a session answer (3) — so a
/// session answer never lends a child a missing right (#1353) — which beats
/// any other question (2), which beats a file's or mode's default hold (1).
pub fn strength(said: &Said) -> u8 {
    match (said.word, said.by) {
        (Word::No, _) => 6,
        (Word::Hold, By::Answer(_)) => match said.scope.call {
            Some(_) => 5,
            None => 3,
        },
        (Word::Hold, By::Mode(Mode::Open)) => 5,
        (Word::Ask, By::Parent) => 4,
        (
            Word::Ask,
            By::Rule(_)
            | By::OwnFile
            | By::Project
            | By::Reserved
            | By::Mode(_)
            | By::Answer(_)
            | By::NoOperator
            | By::Nobody,
        ) => 2,
        (
            Word::Hold,
            By::Rule(_)
            | By::OwnFile
            | By::Project
            | By::Parent
            | By::Reserved
            | By::Mode(Mode::Confirm | Mode::Auto | Mode::Flow)
            | By::NoOperator
            | By::Nobody,
        ) => 1,
    }
}

fn word_of(word: Word) -> Decision {
    match word {
        Word::No => Decision::Deny,
        Word::Ask => Decision::Ask,
        Word::Hold => Decision::Pass,
    }
}

/// The decision about one effect, and whose it is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Decided {
    pub word: Decision,
    pub by: By,
}

/// The strongest so far: its strength, nothing being 0, and its word.
#[derive(Clone, Copy)]
struct Best {
    strong: u8,
    decided: Decided,
}

/// The best after one more statement: it takes over only when it covers the
/// effect and is stronger.
fn step(best: Best, said: &Said, effect: &Effect) -> Best {
    if !covers(&said.scope, effect) {
        return best;
    }
    let strong = strength(said);
    if strong > best.strong {
        Best {
            strong,
            decided: Decided {
                word: word_of(said.word),
                by: said.by,
            },
        }
    } else {
        best
    }
}

/// What the strongest statement about the effect says, the first of equals;
/// with none, a question by nobody.
fn strongest(said: &[Said], effect: &Effect) -> Decided {
    let mut best = Best {
        strong: 0,
        decided: Decided {
            word: Decision::Ask,
            by: By::Nobody,
        },
    };
    let mut index = 0;
    while index < said.len() {
        best = step(best, &said[index], effect);
        index += 1;
    }
    best.decided
}

/// A free run that a `no` bars is refused, before a question about it is
/// put or denied for want of somebody to ask.
fn barred(said: &[Said], effect: &Effect, found: Decided) -> Decided {
    if matches!(found.word, Decision::Deny) || !free_run(effect.act, effect.at) {
        return found;
    }
    match bars(said, effect.call) {
        Some(by) => Decided {
            word: Decision::Deny,
            by,
        },
        None => found,
    }
}

/// What becomes of a question where none may be put.
fn settled(decided: Decided, present: bool, may_ask: bool) -> Decided {
    match decided.word {
        Decision::Ask if !may_ask => Decided {
            word: Decision::Deny,
            by: By::Parent,
        },
        Decision::Ask if !present => Decided {
            word: Decision::Deny,
            by: By::NoOperator,
        },
        Decision::Pass | Decision::Ask | Decision::Deny => decided,
    }
}

/// Decide one effect. `present`: an operator is there to be asked;
/// `may_ask`: this agent may put a question.
pub fn decide(said: &[Said], effect: &Effect, present: bool, may_ask: bool) -> Decided {
    let found = barred(said, effect, strongest(said, effect));
    settled(found, present, may_ask)
}

/// One effect of a call, by its list and its place there, and whose word
/// it got.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Named {
    /// In the call's `would`, not its `must`.
    pub would: bool,
    pub at: usize,
    pub by: By,
}

/// The decision about a call.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Permitted {
    /// The strictest word over what the call must do.
    pub word: Decision,
    /// Every effect that passes.
    pub held: Vec<Named>,
    /// The places in `must` that are to be asked about.
    pub asks: Vec<usize>,
    /// The first of `must` that is refused.
    pub refused: Option<Named>,
    /// What of `would` a `no` takes away, so that the result can say so.
    pub dropped: Vec<Named>,
}

/// Decide a call from what it must do and what it would also use if it
/// may. What it would use never asks and never refuses.
pub fn permit(
    said: &[Said],
    must: &[Effect],
    would: &[Effect],
    present: bool,
    may_ask: bool,
) -> Permitted {
    let mut word = Decision::Pass;
    let mut held = Vec::new();
    let mut asks = Vec::new();
    let mut refused = None;
    let mut dropped = Vec::new();
    let mut at = 0;
    while at < must.len() {
        let decided = decide(said, &must[at], present, may_ask);
        word = combine(word, decided.word);
        let named = Named {
            would: false,
            at,
            by: decided.by,
        };
        match decided.word {
            Decision::Pass => held.push(named),
            Decision::Ask => asks.push(at),
            Decision::Deny => {
                if refused.is_none() {
                    refused = Some(named);
                }
            }
        }
        at += 1;
    }
    let mut at = 0;
    while at < would.len() {
        let found = barred(said, &would[at], strongest(said, &would[at]));
        let named = Named {
            would: true,
            at,
            by: found.by,
        };
        match found.word {
            // the two lists together can name more than one list holds
            Decision::Pass => {
                if held.len() < usize::MAX {
                    held.push(named);
                }
            }
            Decision::Deny => dropped.push(named),
            Decision::Ask => {}
        }
        at += 1;
    }
    Permitted {
        word,
        held,
        asks,
        refused,
        dropped,
    }
}
