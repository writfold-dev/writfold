//! The effort each model takes of itself, as the provider said it (#1573):
//! what a response reports for a request that sent none, else what the
//! plan's list of models names. Nothing is guessed, and nothing is stored.
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use writfold_harness_view::models::Own;

/// What was said, by the model's name as a screen shows it. The model's
/// thread and the reader of the list write; the screen reads.
#[derive(Clone, Debug, Default)]
pub struct Reported(Arc<Mutex<BTreeMap<String, Own>>>);

/// A level's name. Anything else the provider sends is not shown.
fn level(word: &str) -> bool {
    (1..=12).contains(&word.len()) && word.bytes().all(|byte| byte.is_ascii_lowercase())
}

impl Reported {
    fn held(&self) -> MutexGuard<'_, BTreeMap<String, Own>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A response to a request with no effort reported `word`.
    pub fn responded(&self, id: &str, word: &str) {
        if level(word) {
            let word = word.to_owned();
            let own = Own {
                word,
                listed: false,
            };
            self.held().insert(super::short(id), own);
        }
    }

    /// The list names `word` for `id`; what a response reported stands.
    pub fn listed(&self, id: &str, word: &str) {
        if level(word) {
            let word = word.to_owned();
            let own = Own { word, listed: true };
            let mut held = self.held();
            let kept = held.entry(super::short(id)).or_insert_with(|| own.clone());
            if kept.listed {
                *kept = own;
            }
        }
    }

    pub fn of(&self, id: &str) -> Option<Own> {
        self.held().get(&super::short(id)).cloned()
    }

    pub fn all(&self) -> BTreeMap<String, Own> {
        self.held().clone()
    }
}
