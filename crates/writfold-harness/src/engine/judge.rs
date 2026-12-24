//! What becomes of a call (#1350): the effects its tool declared go to
//! Core's `permit` with everything said about the session, and what a call
//! is asked about, is refused, holds and loses is what `permit` returns.
use super::{Engine, Held, ask::numbers};
use crate::standings::Reach;
use crate::tool::{Call, Kind};
use crate::wants::{Act, At, Want, Wants};
use writfold_core::native::approval::Standing;
use writfold_core::native::authority::{self, Effect, Far, Name, Permitted, Said, Scope, Word};

/// The reach the operator's words name an effect by; `None` for what needs
/// no name of its own, as a read of the tree.
pub(crate) fn reach_of(want: &Want) -> Option<Reach> {
    let beyond = matches!(want.at, At::Beyond | At::Guarded);
    Some(match want.act {
        Act::Write if beyond => Reach::Folders,
        Act::Read if beyond => Reach::Folders,
        Act::Write => Reach::Change,
        Act::Run if want.at == At::Guarded => Reach::Outside,
        Act::Reach => Reach::Network,
        Act::Fetch => Reach::Web,
        Act::Push | Act::Publish => Reach::Publish,
        Act::Commit => Reach::Commit,
        Act::Deliver => Reach::Deliver,
        Act::Read
        | Act::Run
        | Act::Send
        | Act::Report
        | Act::Kb
        | Act::Gate
        | Act::Plan
        | Act::Skill
        | Act::Spawn
        | Act::Mail
        | Act::Ask => return None,
    })
}

/// The reaches of what a call does, never empty, in the order a box names
/// them. With no sandbox, its network, folders and changes are that.
pub(crate) fn reaches_in(musts: &[Want]) -> Vec<Reach> {
    let found: Vec<Reach> = musts.iter().filter_map(reach_of).collect();
    let outside = found.contains(&Reach::Outside);
    let order = [
        Reach::Publish,
        Reach::Outside,
        Reach::Network,
        Reach::Folders,
        Reach::Change,
        Reach::Deliver,
        Reach::Commit,
        Reach::Web,
    ];
    let within = |reach| matches!(reach, Reach::Network | Reach::Folders | Reach::Change);
    let mut all: Vec<Reach> = (order.into_iter())
        .filter(|reach| found.contains(reach) && !(outside && within(*reach)))
        // What a publish asks about covers the commit typed with it.
        .filter(|reach| *reach != Reach::Commit || !found.contains(&Reach::Publish))
        .collect();
    if all.is_empty() {
        all.push(Reach::Observe);
    }
    all
}

/// An effect as the kernel reads it.
pub(super) fn effect(call: u64, want: &Want) -> Effect {
    Effect {
        act: want.act,
        at: want.at,
        name: numbers(&want.name),
        call,
    }
}

/// A `no` to every origin not in `listed`.
fn unlisted(listed: &[String]) -> Scope {
    let names = listed
        .iter()
        .map(|origin| numbers(std::slice::from_ref(origin)));
    Scope {
        act: Some(Act::Fetch),
        lo: Far::Beyond,
        hi: Far::Reserved,
        name: Name::But(names.collect()),
        call: None,
    }
}

impl Engine {
    /// The engine's record of `call`, if it holds one.
    pub(super) fn record(&self, call: &Call) -> Option<&Held> {
        let state = self.agents.get(&call.agent)?;
        state.calls.iter().find(|held| held.call.id == call.id)
    }

    /// What `call` does: what its tool declared, or for the calls the
    /// engine performs itself, what the engine knows. An `Err` is why the
    /// call cannot be read, and is its refusal.
    pub(super) fn wants(&self, call: &Call) -> Result<Wants, String> {
        if let Some(said) = self.record(call).and_then(|held| held.wants.as_ref()) {
            return said.clone().map(|wants| *wants);
        }
        match call.kind {
            Kind::Spawn => Ok(Wants::one(Act::Spawn)),
            Kind::Mail => Ok(Wants::one(Act::Mail)),
            Kind::Ask => Ok(Wants::one(Act::Ask)),
            Kind::Read
            | Kind::Write
            | Kind::Shell
            | Kind::Kb
            | Kind::Skill
            | Kind::Deliver
            | Kind::Publish
            | Kind::Commit
            | Kind::Web
            | Kind::Report => undeclared(call),
        }
    }

    /// What `call` must do, with a folder that has become a work folder
    /// counted as the tree it now is (#1293).
    fn musts(&self, call: &Call, wants: &Wants) -> Vec<Want> {
        let worked =
            !call.shows.is_empty() && (call.shows.iter()).all(|shown| self.in_work(&[shown]));
        let tree = |want: &Want| {
            let mut want = want.clone();
            let folder = matches!(want.act, Act::Read | Act::Write);
            if worked && folder && matches!(want.at, At::Beyond | At::Guarded) {
                want.at = At::Tree;
            }
            want
        };
        wants.must.iter().map(tree).collect()
    }

    /// The reaches of what `call` does.
    pub(crate) fn reaches_of(&self, call: &Call) -> Vec<Reach> {
        let wants = self.wants(call).unwrap_or_default();
        reaches_in(&wants.must)
    }

    /// Everything said about `call`: what is said of its agent, what a rule
    /// said of it, the web lists, the project's `never`, and the operator's
    /// answers that cover it.
    pub(super) fn said_of(&self, call: &Call) -> Vec<Said> {
        let mut said = self.authority_of(call.agent);
        let held = self.record(call);
        let id = call.id.0;
        if held.is_some_and(|held| held.ruled) {
            said.push(authority::rule(0, false, id));
        }
        if call.kind == Kind::Web {
            let listed = &self.standings.web_operator;
            said.push(authority::own_file(Word::No, unlisted(listed)));
            let theirs = self.standings.web_project.as_deref();
            said.extend(theirs.and_then(|listed| authority::project(Word::No, unlisted(listed))));
        }
        if call.kind == Kind::Shell && self.standings.forbidden_outside(&call.subject).is_some() {
            let never = Scope {
                act: Some(Act::Run),
                lo: Far::Guarded,
                hi: Far::Guarded,
                name: Name::Any,
                call: Some(id),
            };
            said.extend(authority::project(Word::No, never));
        }
        let answers = held.map(|held| held.answers.as_slice()).unwrap_or_default();
        let covered = self.covered_now(call);
        said.extend(
            (answers.iter().chain(&covered)).filter_map(|asked| authority::answer(id, asked, None)),
        );
        said
    }

    /// What of `call` a session approval of folders or of a branch covers:
    /// those live as statements while the approval is in force.
    fn covered_now(&self, call: &Call) -> Vec<Effect> {
        // A session approval never answers a rule that asks.
        if self.record(call).is_some_and(|held| held.ruled) {
            return Vec::new();
        }
        let folders = self.stands(Reach::Folders) == Standing::Ask && self.folders_covered(call);
        let branch = call.kind == Kind::Commit && self.branch_covered(call);
        if !folders && !branch {
            return Vec::new();
        }
        let wants = self.wants(call).unwrap_or_default();
        (wants.must.iter())
            .filter(|want| match reach_of(want) {
                Some(Reach::Folders) => folders && want.act == Act::Read,
                Some(Reach::Commit) => branch,
                _ => false,
            })
            .map(|want| effect(call.id.0, want))
            .collect()
    }

    /// Core's `permit` over what `call` must do and would also use, as
    /// everything said stands now.
    pub(super) fn permitted(&self, call: &Call, wants: &Wants) -> (Vec<Want>, Permitted) {
        let musts = self.musts(call, wants);
        let made = |want: &Want| effect(call.id.0, want);
        let must: Vec<Effect> = musts.iter().map(made).collect();
        let would: Vec<Effect> = wants.would.iter().map(made).collect();
        let said = self.said_of(call);
        let permitted = authority::permit(&said, &must, &would, !self.no_operator, true);
        (musts, permitted)
    }

    /// What a box about `call` would ask, as the answer to it names it.
    pub(super) fn asks_of(&self, call: &Call) -> Vec<Effect> {
        let Ok(wants) = self.wants(call) else {
            return Vec::new();
        };
        let (musts, permitted) = self.permitted(call, &wants);
        (permitted.asks.iter())
            .filter_map(|at| musts.get(*at))
            .map(|want| effect(call.id.0, want))
            .collect()
    }
}

#[cfg(not(test))]
fn undeclared(call: &Call) -> Result<Wants, String> {
    Err(format!(
        "not run: the tool `{}` did not say what this call does",
        call.tool
    ))
}

/// In this crate's own tests no tool says what a call does: the fixture
/// stands in for them.
#[cfg(test)]
fn undeclared(call: &Call) -> Result<Wants, String> {
    Ok(super::tests::declared::of(call))
}
