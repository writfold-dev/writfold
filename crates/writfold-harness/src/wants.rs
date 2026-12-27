//! What a call does (#1350): its effects, as its tool says them before it
//! runs. The host classifies each target once, when the model's call
//! arrives, and the effects are journaled with the call, so a replay never
//! classifies. A name is kept in words; Core's statements take it interned.
use crate::id::AgentId;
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
    pub(crate) fn effect(&self, call: u64) -> Effect {
        Effect {
            act: self.act,
            at: self.at,
            name: numbers(&self.name),
            call,
        }
    }

    /// An effect on the work tree as a whole.
    pub fn tree(act: Act) -> Want {
        Want::new(act, At::Tree, Vec::new())
    }
}

/// A word as the proved kernel reads it: a number that is equal exactly
/// when the words are equal (FNV-1a over its bytes).
fn number(word: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in word.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

pub(crate) fn numbers(words: &[String]) -> Vec<u64> {
    words.iter().map(|word| number(word)).collect()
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
