//! An obligation carried from an earlier turn, under a hook host (#932, the
//! stop-scope RFC). The host marks no end of a turn, so it is read from what
//! the stop does: a stop that blocks continues the turn, and one that does
//! not ends it. What it then still owes is what the agent's next turn may
//! carry, by the proved `native::turn::carried`; a turn that ends owing
//! nothing forgets. A turn the operator interrupts asks no stop site, so it
//! changes nothing here.
use super::require::Owed;
use super::rules::Rule;
use super::stop_read::Standing;
use serde_json::{Map, Value, json};
use writfold_core::guard::{Fact, Mode, all_met};
use writfold_core::native::turn;

/// Who knows where a turn begins: the harness, which carries itself, or
/// only the draft.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Turns {
    Hosts,
    Kept,
}

/// The draft key: `{actor: {owed: [...], told: bool}}`, the main agent's
/// actor being the empty name.
pub const CARRIED: &str = "stop_carried";

/// One enforced rule the stop finds unmet.
pub struct Owing {
    brought: Option<String>,
    words: String,
}

/// The enforced rules that are unmet, with what tells each obligation from
/// another.
pub fn owing(
    rules: &[&Rule],
    evaluated: &[Option<Vec<Owed>>],
    standing: &[Standing],
) -> Vec<Owing> {
    (rules.iter().zip(evaluated).zip(standing))
        .filter_map(|((rule, owed), st)| {
            let owed = owed.as_ref()?;
            let facts: Vec<Fact> = owed.iter().map(|one| one.fact).collect();
            if rule.mode != Mode::Enforce || all_met(&facts) {
                return None;
            }
            let texts: Vec<&str> = (owed.iter())
                .filter(|one| !writfold_core::guard::met(one.fact))
                .map(|one| one.text.as_str())
                .collect();
            Some(Owing {
                brought: super::stop::brought(rule, st),
                words: format!("{} ({}: {})", texts.join("; "), rule.id, rule.path),
            })
        })
        .collect()
}

/// What the draft keeps of `actor`'s last turn.
fn kept<'d>(d: &'d Map<String, Value>, actor: Option<&str>) -> Option<&'d Value> {
    d.get(CARRIED)?.get(actor.unwrap_or(""))
}

/// The obligations `actor`'s last turn ended owing.
fn last(d: &Map<String, Value>, actor: Option<&str>) -> Vec<String> {
    let owed = kept(d, actor).and_then(|one| one["owed"].as_array());
    (owed.into_iter().flatten())
        .filter_map(|one| one.as_str().map(str::to_owned))
        .collect()
}

/// Whether the stop owes only what the last turn already ended owing.
pub fn carried(d: &Map<String, Value>, actor: Option<&str>, owing: &[Owing]) -> bool {
    let last = last(d, actor);
    let known: Vec<bool> = (owing.iter())
        .map(|one| (one.brought.as_ref()).is_some_and(|one| last.contains(one)))
        .collect();
    turn::carried(&known)
}

/// The turn ends: keep what it owes for the next one, and give the words
/// the model is told when this turn only `carried` and was not told yet.
pub fn ended(
    d: &mut Map<String, Value>,
    actor: Option<&str>,
    owing: &[Owing],
    carried: bool,
) -> Option<String> {
    let before = last(d, actor);
    let told = kept(d, actor).is_some_and(|one| one["told"].as_bool() == Some(true));
    let owed: Vec<&String> = owing
        .iter()
        .filter_map(|one| one.brought.as_ref())
        .collect();
    let same = told && owed.iter().all(|one| before.contains(one));
    let mut all = d
        .get(CARRIED)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if owed.is_empty() {
        all.remove(actor.unwrap_or(""));
    } else {
        let entry = json!({"owed": owed, "told": carried || same});
        all.insert(actor.unwrap_or("").to_owned(), entry);
    }
    d.insert(CARRIED.into(), Value::Object(all));
    (carried && !same).then(|| {
        let words: Vec<&str> = owing.iter().map(|one| one.words.as_str()).collect();
        format!("still owed from an earlier turn: {}", words.join("; "))
    })
}
