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

/// A yes to `effect`'s act and rung over the targets `name` says.
fn yes(request: u64, effect: &Effect, name: Name, call: Option<u64>) -> Said {
    let reach = far(effect.act, effect.at);
    Said {
        word: Word::Hold,
        by: By::Answer(request),
        scope: Scope {
            act: Some(effect.act),
            lo: reach,
            hi: reach,
            name,
            call,
        },
    }
}

/// Whether no answer for the session is given for `effect`.
fn never_kept(effect: &Effect) -> bool {
    rank(far(effect.act, effect.at)) > rank(Far::Beyond)
}

/// The answer to the question `request` about `effect`. With no `wide`: this
/// very call, and what was asked about. With `wide`: for the session, the
/// targets that begin with that many of the name's words, and no statement
/// at all for what is guarded or reserved, or for a beginning with no word.
pub fn answer(request: u64, effect: &Effect, wide: Option<usize>) -> Option<Said> {
    let count = match wide {
        None => {
            let name = beginning(first(&effect.name, effect.name.len()));
            return Some(yes(request, effect, name, Some(effect.call)));
        }
        Some(count) => count,
    };
    if never_kept(effect) {
        return None;
    }
    let words = first(&effect.name, count);
    if words.is_empty() {
        None
    } else {
        Some(yes(request, effect, Name::Under(words), None))
    }
}

/// The answer for the session to the whole act: every target at `effect`'s
/// rung, and no statement for what is guarded or reserved. No width of
/// [`answer`] says it, so a name that came out empty never does.
pub fn answer_whole(request: u64, effect: &Effect) -> Option<Said> {
    if never_kept(effect) {
        None
    } else {
        Some(yes(request, effect, Name::Any, None))
    }
}
