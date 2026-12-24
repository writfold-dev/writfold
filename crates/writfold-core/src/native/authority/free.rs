//! A free run is the operator's own shell: it can do what other acts name,
//! so a `no` about any of them keeps it in the sandbox. Reserved places are
//! left out: every session says `reserved()`, which is about Writfold's own
//! writers, and git writes `.git` from a free shell; were they implied,
//! nothing would ever run free.
use super::{Act, At, By, Far, Name, Said, Scope, Word, far, number, rank};

/// What a free run implies.
const IMPLIED: [(Act, At); 15] = [
    (Act::Read, At::Tree),
    (Act::Read, At::Beyond),
    (Act::Read, At::Guarded),
    (Act::Write, At::Tree),
    (Act::Write, At::Beyond),
    (Act::Write, At::Guarded),
    (Act::Reach, At::Beyond),
    (Act::Reach, At::Guarded),
    (Act::Push, At::Beyond),
    (Act::Push, At::Guarded),
    (Act::Commit, At::Tree),
    (Act::Gate, At::Tree),
    (Act::Plan, At::Tree),
    (Act::Publish, At::Beyond),
    (Act::Deliver, At::Beyond),
];

/// Whether an act on a place is a run past the sandbox to what is guarded.
pub fn free_run(act: Act, at: At) -> bool {
    number(act) == number(Act::Run) && rank(far(act, at)) == rank(Far::Guarded)
}

/// Whether a scope could be about `act` on a place in this call: the target's
/// name is not known, so any name might be it.
pub fn might(scope: &Scope, act: Act, at: At, call: u64) -> bool {
    let reach = rank(far(act, at));
    let about = match scope.act {
        Some(of) => number(of) == number(act),
        None => true,
    };
    let named = match &scope.name {
        Name::Any | Name::Under(_) | Name::But(_) => true,
        Name::Call(of) => *of == call,
    };
    about && rank(scope.lo) <= reach && reach <= rank(scope.hi) && named
}

/// Whether a scope might be about anything a free run implies.
fn implies(scope: &Scope, call: u64) -> bool {
    let mut found = false;
    let mut index = 0;
    while index < IMPLIED.len() {
        let (act, at) = IMPLIED[index];
        if might(scope, act, at, call) {
            found = true;
        }
        index += 1;
    }
    found
}

/// Whose `no` keeps a free run of this call in the sandbox: the first `no`
/// that might be about something it implies.
pub fn bars(said: &[Said], call: u64) -> Option<By> {
    let mut found = None;
    let mut index = 0;
    while index < said.len() {
        let one = &said[index];
        let no = matches!(one.word, Word::No);
        if found.is_none() && no && implies(&one.scope, call) {
            found = Some(one.by);
        }
        index += 1;
    }
    found
}
