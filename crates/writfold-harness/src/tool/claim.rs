//! A claim just before each act (#1430). A tool says what it is about to
//! do; a claim the call's permit holds passes. One it does not hold is put
//! to the kernel, under what was said as the call started: a plain allow
//! does the act and says that the declaration was wrong, and anything else
//! refuses it. Nothing is asked in the middle of an act.
use super::{Allowed, Call};
use crate::id::AgentId;
use crate::wants::{Act, At, Places, Want};
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use writfold_core::guard::Decision;
use writfold_core::native::authority::{self, Said};

/// What a claim that is not held is judged by: everything said about the
/// call as it started.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Judge {
    pub(crate) said: Vec<Said>,
    pub(crate) present: bool,
}

impl Judge {
    /// Whether the kernel passes `want` with no question.
    fn passes(&self, call: u64, want: &Want) -> bool {
        let must = [want.effect(call)];
        let permitted = authority::permit(&self.said, &must, &[], self.present, true);
        permitted.word == Decision::Pass
    }
}

/// A claim that passed: what a helper that writes, connects or starts
/// something takes, so that an act with no claim does not compile. Only
/// [`Claims`] makes one.
#[derive(Debug)]
pub struct Claimed {
    want: Want,
}

impl Claimed {
    pub fn want(&self) -> &Want {
        &self.want
    }
}

#[cfg(any(test, feature = "testing"))]
impl Claimed {
    /// For a test that calls a helper by itself.
    pub fn unchecked() -> Self {
        Claimed {
            want: Want::tree(Act::Run),
        }
    }
}

/// The permit of a running call and what it has claimed. Reads as the
/// [`Allowed`] it was made from.
pub struct Claims<'a> {
    call: &'a Call,
    allowed: &'a Allowed,
    places: &'a dyn Places,
    log: Mutex<Log>,
    /// Set only by [`Claims::unchecked`]: every claim passes.
    unchecked: bool,
}

#[derive(Default)]
struct Log {
    done: Vec<Want>,
    faults: Vec<String>,
}

impl std::ops::Deref for Claims<'_> {
    type Target = Allowed;

    fn deref(&self) -> &Allowed {
        self.allowed
    }
}

/// Whether holding `held` holds `want`: the same act in the same place, on
/// the same target, or on one under a held folder. A tree named by nothing
/// is the whole tree.
fn covers(held: &Want, want: &Want) -> bool {
    if held.act != want.act || held.at != want.at {
        return false;
    }
    let folder = matches!(held.act, Act::Read | Act::Write) && !held.name.is_empty();
    held.name == want.name
        || (held.at == At::Tree && held.name.is_empty())
        || (folder && want.name.starts_with(&held.name))
}

fn written(want: &Want) -> String {
    let name = want.name.join("/");
    format!("{:?} {:?} {name}", want.act, want.at)
        .to_lowercase()
        .trim_end()
        .to_owned()
}

impl<'a> Claims<'a> {
    pub fn new(call: &'a Call, allowed: &'a Allowed, places: &'a dyn Places) -> Self {
        Claims {
            call,
            allowed,
            places,
            log: Mutex::default(),
            unchecked: false,
        }
    }

    /// For a test of what a tool does, apart from what it may: no claim is
    /// judged.
    #[cfg(any(test, feature = "testing"))]
    pub fn unchecked(call: &'a Call, allowed: &'a Allowed, places: &'a dyn Places) -> Self {
        Claims {
            unchecked: true,
            ..Claims::new(call, allowed, places)
        }
    }

    fn holds_want(&self, want: &Want) -> bool {
        (self.allowed.held.iter()).any(|held| covers(held, want))
    }

    /// The agent the call is of.
    fn agent(&self) -> AgentId {
        self.call.agent
    }

    fn classified(&self, act: Act, path: &str) -> Want {
        let (at, name) = if act == Act::Read {
            self.places.reading(self.agent(), path)
        } else {
            self.places.path(self.agent(), path)
        };
        Want::new(act, at, name)
    }

    /// Claim `act` on the file or folder at `target`, which the call named
    /// `named`: classified now, by the classifier its declaration used.
    pub fn path(&self, act: Act, named: &str, target: &Path) -> Result<Claimed, String> {
        let want = self.classified(act, &target.to_string_lossy());
        // What the model named resolves elsewhere now: the world moved, and
        // the declaration was not wrong.
        let moved = !self.holds_want(&self.classified(act, named));
        self.judged(want, moved)
    }

    /// Claim an act whose target is not a path.
    pub fn act(&self, want: Want) -> Result<Claimed, String> {
        self.judged(want, false)
    }

    fn judged(&self, want: Want, moved: bool) -> Result<Claimed, String> {
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        if self.unchecked || self.holds_want(&want) {
            log.done.push(want.clone());
            return Ok(Claimed { want });
        }
        let passes = self.allowed.judge.passes(self.call.id.0, &want);
        let held: Vec<String> = self.allowed.held.iter().map(written).collect();
        let why = if moved {
            "what it names resolves elsewhere than when the call was judged"
        } else {
            "this is a bug of Writfold's: the tool did not declare it"
        };
        let done = if passes {
            "done, since your mode and rights pass it with no question"
        } else {
            "refused"
        };
        log.faults.push(format!(
            "claimed {}; held: {}; {done}; {why}",
            written(&want),
            held.join(", ")
        ));
        if passes {
            log.done.push(want.clone());
            return Ok(Claimed { want });
        }
        Err(format!("refused: {} was not held: {why}", written(&want)))
    }

    /// What was claimed and passed.
    pub fn performed(&self) -> Vec<Want> {
        let log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        log.done.clone()
    }

    /// The claims the permit did not hold, a line each; the result carries
    /// them, so the journal keeps them.
    pub fn faults(&self) -> Vec<String> {
        let log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        log.faults.clone()
    }
}
