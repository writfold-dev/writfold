//! The one session yes a run past the sandbox may have (#1351): to the very
//! act that was shown. What comes of it is an ordinary answer naming the
//! later call, so what is guarded still passes only by an answer or in open.
use super::{Act, Effect, Far, Said, answer, far, rank};
use alloc::vec::Vec;

/// A folder a command is shown, and whether for writing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Bind {
    pub path: Vec<u64>,
    pub write: bool,
}

/// A run as its box showed it: the command's words, the folder it starts
/// in, whether it has the network, and the folders it is shown.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Run {
    pub words: Vec<u64>,
    pub folder: Vec<u64>,
    pub network: bool,
    pub binds: Vec<Bind>,
}

/// Whether the two lists hold the same numbers in the same order.
fn same_words(a: &[u64], b: &[u64]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut same = true;
    let mut index = 0;
    while index < a.len() {
        if a[index] != b[index] {
            same = false;
        }
        index += 1;
    }
    same
}

/// Whether two shown folders are one folder for one use.
fn same_bind(a: &Bind, b: &Bind) -> bool {
    let path = same_words(&a.path, &b.path);
    let write = a.write == b.write;
    if path { write } else { false }
}

/// Whether the two lists name the same folders, each for the same use.
fn same_binds(a: &[Bind], b: &[Bind]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut same = true;
    let mut index = 0;
    while index < a.len() {
        if !same_bind(&a[index], &b[index]) {
            same = false;
        }
        index += 1;
    }
    same
}

/// Whether the run now asked for is the one that was shown, in everything.
pub fn same_run(shown: &Run, now: &Run) -> bool {
    same_words(&shown.words, &now.words)
        && same_words(&shown.folder, &now.folder)
        && shown.network == now.network
        && same_binds(&shown.binds, &now.binds)
}

/// The statement a session yes to the run `shown` makes of `effect`, the
/// run past the sandbox that `now` asks for: an answer for that call, and
/// none for any other act or any other run.
pub fn again(request: u64, shown: &Run, now: &Run, effect: &Effect) -> Option<Said> {
    let free =
        matches!(effect.act, Act::Run) && rank(far(effect.act, effect.at)) == rank(Far::Guarded);
    if free && same_run(shown, now) {
        answer(request, effect, None)
    } else {
        None
    }
}
