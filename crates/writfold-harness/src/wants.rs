//! What a call does (#1350): its effects, as its tool says them before it
//! runs. The host classifies each target once, when the model's call
//! arrives, and the effects are journaled with the call, so a replay never
//! classifies. A name is kept in words; Core's statements take it interned,
//! in the session's table of [`Names`].
use crate::id::AgentId;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use writfold_core::native::authority::Effect;
pub use writfold_core::native::authority::{Act, At};

/// One thing a call does, to one target.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Want {
    pub act: Act,
    pub at: At,
    /// The target in words or path components; empty when it has no name.
    pub name: Vec<String>,
}

impl Want {
    pub fn new(act: Act, at: At, name: Vec<String>) -> Want {
        Want { act, at, name }
    }

    /// The effect of this, of the call numbered `call`, as the kernel
    /// reads it.
    pub(crate) fn effect(&self, names: &Names, call: u64) -> Effect {
        Effect {
            act: self.act,
            at: self.at,
            name: names.numbers(&self.name),
            call,
        }
    }

    /// An effect on the work tree as a whole.
    pub fn tree(act: Act) -> Want {
        Want::new(act, At::Tree, Vec::new())
    }
}

/// The session's table of words: each word it has met has a number of its
/// own, so that two numbers are equal exactly when the words are. The proved
/// kernel compares commands, their leading words, folders, origins and bind
/// paths by these numbers alone. A resume fills a new table from the words
/// the journal kept; no number is ever written down.
#[derive(Clone, Debug, Default)]
pub(crate) struct Names(Arc<Mutex<BTreeMap<String, u64>>>);

impl Names {
    pub(crate) fn numbers(&self, words: &[String]) -> Vec<u64> {
        let mut table = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        words
            .iter()
            .map(|word| match table.get(word) {
                Some(number) => *number,
                None => {
                    // A table of strings in memory never nears the last number.
                    let number = u64::try_from(table.len()).unwrap_or(u64::MAX);
                    table.insert(word.clone(), number);
                    number
                }
            })
            .collect()
    }
}

/// The table is how words are written for the kernel, no part of what a
/// record that carries it says.
impl PartialEq for Names {
    fn eq(&self, _: &Names) -> bool {
        true
    }
}

impl Eq for Names {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_stands_for_one_word() {
        let names = Names::default();
        let words = ["make", "check", "make", "", "check "].map(str::to_owned);
        let numbers = names.numbers(&words);
        for (a, x) in words.iter().zip(&numbers) {
            for (b, y) in words.iter().zip(&numbers) {
                assert_eq!(a == b, x == y, "{a:?} {b:?}");
            }
        }
        // A clone is the same table.
        assert_eq!(names.clone().numbers(&words), numbers);
    }
}

/// Every effect of one call.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Wants {
    /// What the call cannot do without.
    pub must: Vec<Want>,
    /// What it would also use when that is already held.
    pub would: Vec<Want>,
}

impl Wants {
    pub fn must(must: Vec<Want>) -> Wants {
        Wants {
            must,
            would: Vec::new(),
        }
    }

    pub fn one(act: Act) -> Wants {
        Wants::must(vec![Want::tree(act)])
    }
}

/// The host's classifier of targets.
pub trait Places: Sync {
    /// Where `path`, as `agent` named it, lies, every link followed; its
    /// components.
    fn path(&self, agent: AgentId, path: &str) -> (At, Vec<String>);

    /// [`Self::path`] for a call that only reads: a reserved place is free
    /// to read in the trees alone, and elsewhere lies where any other path
    /// does (#1350).
    fn reading(&self, agent: AgentId, path: &str) -> (At, Vec<String>) {
        self.path(agent, path)
    }

    /// Why no file tool opens `path` in any mode (#1350); nothing for a path
    /// that may be judged.
    fn barred(&self, agent: AgentId, path: &str) -> Option<String> {
        let _ = (agent, path);
        None
    }

    /// Why no file tool changes `path` in any mode, though it may be read.
    fn unwritten(&self, agent: AgentId, path: &str) -> Option<String> {
        let _ = (agent, path);
        None
    }
}

/// A host that classifies nothing: what it cannot read is the farthest it
/// could be.
pub struct Unread;

impl Places for Unread {
    fn path(&self, _agent: AgentId, path: &str) -> (At, Vec<String>) {
        (At::Guarded, vec![path.to_owned()])
    }
}
