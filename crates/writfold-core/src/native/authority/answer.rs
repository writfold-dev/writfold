//! The operator's yes to a question about one effect. It names that effect's
//! act and rung, so a yes to one origin covers neither the call's redirect to
//! another nor one to this machine.
use super::{By, Effect, Far, Name, Said, Scope, Word, far, rank};
use alloc::vec::Vec;

/// The first `count` of `words`.
fn first(words: &[u64], count: usize) -> Vec<u64> {
    let mut out = Vec::new();
    let mut index = 0;
    while index < words.len() && index < count {
        out.push(words[index]);
        index += 1;
    }
    out
}

/// The targets beginning with `words`; with no word, every target.
fn beginning(words: Vec<u64>) -> Name {
    if words.is_empty() {
        Name::Any
    } else {
        Name::Under(words)
    }
}

/// The answer to the question `request` about `effect`. With no `wide`: this
/// very call, and what was asked about. With `wide`: for the session, the
/// targets that begin with that many of the name's words, and no statement
/// at all for what is guarded or reserved.
pub fn answer(request: u64, effect: &Effect, wide: Option<usize>) -> Option<Said> {
    let reach = far(effect.act, effect.at);
    let (count, call) = match wide {
        None => (effect.name.len(), Some(effect.call)),
        Some(count) => {
            if rank(reach) > rank(Far::Beyond) {
                return None;
            }
            (count, None)
        }
    };
    Some(Said {
        word: Word::Hold,
        by: By::Answer(request),
        scope: Scope {
            act: Some(effect.act),
            lo: reach,
            hi: reach,
            name: beginning(first(&effect.name, count)),
            call,
        },
    })
}
