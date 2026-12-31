//! A claim just before each act (#1430). A tool says what it is about to
//! do; a claim the call's permit holds passes. One it does not hold is put
//! to the kernel, under what was said as the call started: a plain allow
//! does the act and says that the declaration was wrong, and anything else
//! refuses it. Nothing is asked in the middle of an act.
use super::{Allowed, Call, Tool};
use crate::id::AgentId;
use crate::wants::{Act, At, Names, Places, Want};
use std::marker::PhantomData;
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
    /// What the call's tool declared when it was judged.
    pub(crate) declared: Vec<Want>,
    /// The session's table of words, as `said` is written in it.
    pub(crate) names: Names,
    /// The session approval whose yes to this very run `said` carries.
    pub(crate) again: Option<u64>,
}

impl Judge {
    /// Whether the kernel passes `want` with no question.
    fn passes(&self, call: u64, want: &Want) -> bool {
        let must = [want.effect(&self.names, call)];
        let permitted = authority::permit(&self.said, &must, &[], self.present, true);
        permitted.word == Decision::Pass
    }
}

#[cfg(any(test, feature = "testing"))]
impl Judge {
    /// For a test whose claim the kernel is to judge: these words, and
    /// whether an operator is at the terminal.
    pub fn of(said: Vec<Said>, present: bool) -> Self {
        Judge {
            said,
            present,
            declared: Vec::new(),
            names: Names::default(),
            again: None,
        }
    }

    /// An operator at the terminal whose own file lists `origin`, said as
    /// the engine says it.
    pub fn listing(origin: &str) -> Self {
        use writfold_core::native::authority::{Far, Name, Scope, Word};
        let names = Names::default();
        let scope = Scope {
            act: Some(Act::Fetch),
            lo: Far::Beyond,
            hi: Far::Beyond,
            name: Name::Under(names.numbers(&[origin.to_owned()])),
            call: None,
        };
        let said = vec![authority::own_file(Word::Hold, scope)];
        Judge {
            names,
            ..Judge::of(said, true)
        }
    }
}

/// A claim that passed: what a helper that writes, connects or starts
/// something takes, so that an act with no claim does not compile. Only
/// [`Claims`] makes one, and it lasts no longer than they do.
#[derive(Debug)]
pub struct Claimed<'c> {
    want: Want,
    of: PhantomData<&'c ()>,
}

impl Claimed<'_> {
    pub fn want(&self) -> &Want {
        &self.want
    }

    /// A helper's own act, and no other, is what it takes a claim for.
    pub fn of(&self, act: Act) -> Result<(), String> {
        let claimed = self.want.act;
        (claimed == act).then_some(()).ok_or_else(|| {
            format!("refused: a claim to {claimed:?} is not one to {act:?}: a bug of Writfold's")
        })
    }
}

#[cfg(any(test, feature = "testing"))]
impl Claimed<'static> {
    /// For a test that calls a helper by itself.
    pub fn unchecked(act: Act) -> Self {
        Claimed {
            want: Want::tree(act),
            of: PhantomData,
        }
    }
}

/// The permit of a running call and what it has claimed. Reads as the
/// [`Allowed`] it was made from.
pub struct Claims<'a> {
    call: &'a Call,
    allowed: &'a Allowed,
    places: &'a dyn Places,
    /// The call's tool, to ask again what it declares.
    tool: Option<&'a dyn Tool>,
    log: Mutex<Log>,
    /// Set only by [`Claims::unchecked`]: every claim passes.
    unchecked: bool,
}

#[derive(Default)]
struct Log {
    done: Vec<Want>,
    faults: Vec<String>,
    class: Option<super::ResultClass>,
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
    /// True only when constructed via [`Claims::unchecked`] in unit tests.
    pub fn is_unchecked(&self) -> bool {
        self.unchecked
    }

    pub fn new(call: &'a Call, allowed: &'a Allowed, places: &'a dyn Places) -> Self {
        Claims {
            call,
            allowed,
            places,
            tool: None,
            log: Mutex::default(),
            unchecked: false,
        }
    }

    /// With the tool that declared the call, so that a claim that is not
    /// held can say why.
    pub(crate) fn declaring(mut self, tool: &'a dyn Tool) -> Self {
        self.tool = Some(tool);
        self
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

    /// Whether `want` is held, for a tool that does without the act where
    /// it is not.
    pub fn holds(&self, want: &Want) -> bool {
        self.unchecked || self.holds_want(want)
    }

    /// Why `want` is not held. It has moved only when the tool, asked again,
    /// declares other than it did when the call was judged.
    fn why_not_held(&self, want: &Want) -> &'static str {
        let then = &self.allowed.judge.declared;
        let now = self.tool.and_then(|tool| {
            let wants = tool.effects(self.call.agent, self.call, self.places);
            wants.ok().map(|wants| [wants.must, wants.would].concat())
        });
        match now {
            Some(now) if !then.is_empty() && now != *then => {
                "what the call names resolves elsewhere than when it was judged; call it again"
            }
            Some(now) if !now.iter().any(|one| covers(one, want)) => {
                "the tool did not declare it: this is a bug of Writfold's"
            }
            _ => "it was not passed when the call was judged",
        }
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

    /// Claim `act` on the file or folder at `target`, classified now by the
    /// classifier its declaration used.
    pub fn path<'s>(&'s self, act: Act, target: &Path) -> Result<Claimed<'s>, String> {
        self.act(self.classified(act, &target.to_string_lossy()))
    }

    /// Claim an act whose target is not a path.
    pub fn act<'s>(&'s self, want: Want) -> Result<Claimed<'s>, String> {
        self.judged(want)
    }

    /// Claim the next hop of a redirect. No declaration can name where a
    /// server sends a request, so one the permit does not hold is no fault
    /// of the tool: the kernel is asked, and only a plain allow follows it.
    pub fn hop<'s>(&'s self, want: Want) -> Result<Claimed<'s>, String> {
        let passes = self.unchecked
            || self.holds_want(&want)
            || self.allowed.judge.passes(self.call.id.0, &want);
        if !passes {
            return Err(format!(
                "refused: {} is not passed without a question",
                written(&want)
            ));
        }
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        log.done.push(want.clone());
        Ok(Claimed {
            want,
            of: PhantomData,
        })
    }

    fn judged<'s>(&'s self, want: Want) -> Result<Claimed<'s>, String> {
        let claimed = |want| Claimed {
            want,
            of: PhantomData,
        };
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        if self.unchecked || self.holds_want(&want) {
            log.done.push(want.clone());
            return Ok(claimed(want));
        }
        let passes = self.allowed.judge.passes(self.call.id.0, &want);
        let held: Vec<String> = self.allowed.held.iter().map(written).collect();
        let why = self.why_not_held(&want);
        let done = if passes {
            "done, since what is said of this call passes it with no question"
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
            return Ok(claimed(want));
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

    /// Record the closed outcome class where the result is made (#1514).
    pub fn classify(&self, class: super::ResultClass) {
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        log.class = Some(class);
    }

    /// The closed outcome class set by the tool, if any.
    pub fn result_class(&self) -> Option<super::ResultClass> {
        let log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        log.class
    }
}
