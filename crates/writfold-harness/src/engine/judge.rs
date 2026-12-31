//! What becomes of a call (#1350): the effects its tool declared go to
//! Core's `permit` with everything said about the session, and what a call
//! is asked about, is refused, holds and loses is what `permit` returns.
use super::approvals::{self, guarded_send};
use super::{Engine, Held};
use crate::detail::Detail;
use crate::event::{Command, Wanted};
use crate::id::{AgentId, CallId};
use crate::site::Verdict;
use crate::standings::{Reach, reach_of, reaches_in};
use crate::tool::{Call, Kind};
use crate::turn::Phase;
use crate::wants::Names;
use crate::wants::{Act, At, Want, Wants};
use writfold_core::guard::Decision;
use writfold_core::native::approval;
use writfold_core::native::approval::Standing;
use writfold_core::native::authority::{self, By, Effect, Far, Name, Permitted, Said, Scope, Word};

/// Fetching from the one `origin`.
fn origin_named(names: &Names, origin: &String) -> Scope {
    Scope {
        act: Some(Act::Fetch),
        lo: Far::Beyond,
        hi: Far::Beyond,
        name: Name::Under(names.numbers(std::slice::from_ref(origin))),
        call: None,
    }
}

/// A `no` to every origin not in `listed`.
fn unlisted(names: &Names, listed: &[String]) -> Scope {
    let listed = listed
        .iter()
        .map(|origin| names.numbers(std::slice::from_ref(origin)));
    Scope {
        act: Some(Act::Fetch),
        lo: Far::Beyond,
        hi: Far::Reserved,
        name: Name::But(listed.collect()),
        call: None,
    }
}

impl Held {
    /// The engine's record of a call that was just asked for.
    pub(super) fn new(id: CallId, agent: AgentId, want: Wanted) -> Self {
        Held {
            call: Call {
                id,
                agent,
                tool: want.tool,
                kind: want.kind,
                subject: want.subject,
                args: want.args,
                net: want.net,
                shows: want.shows,
                commit: want.commit,
            },
            outcome: None,
            refusal: None,
            child_said: None,
            child_status: None,
            owed: None,
            owed_step: false,
            answered: false,
            started_shown: false,
            ruled: false,
            asked: Vec::new(),
            answers: Vec::new(),
            session: Vec::new(),
            yes: approvals::Yes::default(),
            again: None,
            wants: want.wants,
            unread: want.unread,
            deadline: None,
            verdict_stamps: super::recheck::VerdictStamps::default(),
        }
    }
}

impl Engine {
    /// The engine's record of `call`, if it holds one.
    pub(super) fn record(&self, call: &Call) -> Option<&Held> {
        let state = self.agents.get(&call.agent)?;
        state.calls.iter().find(|held| held.call.id == call.id)
    }

    /// Keep what a box about to be raised asks, so that a yes to it names
    /// exactly that.
    pub(super) fn note_asks(&mut self, agent: AgentId, pos: usize, call: &Call) {
        let asks = self.asks_of(call);
        if let Some(record) = self.record_at(agent, pos) {
            record.asked = asks;
        }
    }

    /// The box of `call`. One about what the agent was not given says so,
    /// and offers nothing that lasts.
    pub(super) fn boxed(
        &self,
        agent: AgentId,
        call: &Call,
        owed: Option<(String, Option<String>)>,
        lent: &[&str],
    ) -> Detail {
        let reaching = self.reaching(call);
        let mut detail = crate::detail::of_reaching(call, self.digest.of(call), &reaching);
        crate::detail::publishing(&mut detail, call, &self.standings);
        if owed.is_none() {
            detail.asks = self.why_asked(call);
            detail.asks.extend(self.web_rows(call));
            if let Some(row) = super::unlisted::model_row(self, call) {
                detail.does = "start a child on a model on no list".to_owned();
                detail.asks.push(row);
            }
            detail.once = self.why_once(call);
            detail.offered = self.offered(call);
            detail.network = lent.is_empty() && self.network_question(call);
            detail.exact = self.held_reach(call) == Some(approval::Reach::Outside);
            if let Some(commit) = &mut detail.commit
                && !self.branch_offered(call)
            {
                commit.branch = None;
            }
            let (work, repos) = self.work_offer(call);
            detail.work = work;
            detail.work_meta = crate::detail::WorkMeta {
                repos,
                own_kept: call.shows.iter().any(|shown| shown.own),
                keepable: approvals::work::keepable_offer(call, &detail.offered, &detail.work),
                send_provider: None,
                proposal: detail.work_meta.proposal.take(),
            };
            super::unlisted::fill_cross_provider_detail(self, call, &mut detail);
            detail.shown = self.already_shown(call);
            self.worked_already(call, &mut detail.instead);
        }
        detail.owed = owed;
        if !lent.is_empty() {
            let who = super::address_of(self, agent).unwrap_or("this agent");
            detail.once = vec![format!(
                "{who} was started without {}: a yes gives it for this call only",
                lent.join(" and ")
            )];
            detail.offered.clear();
            detail.work.clear();
            detail.work_meta.repos = 0;
            detail.work_meta.keepable = false;
            if let Some(commit) = &mut detail.commit {
                commit.branch = None;
            }
        }
        detail
    }

    /// A session approval by words answers only what it is held for: the
    /// network, or the free run, which has the network; and the publish its
    /// words name. Whether that is all the call would be asked is `permit`'s
    /// word: what is left is asked.
    pub(super) fn answered_by_words(&mut self, agent: AgentId, pos: usize, call: &Call) -> bool {
        let outside = self.held_reach(call) == Some(approval::Reach::Outside);
        let named = |effect: &Effect| match effect.act {
            Act::Reach | Act::Fetch | Act::Publish | Act::Push => true,
            Act::Run => outside && effect.at == At::Guarded,
            Act::Read
            | Act::Write
            | Act::Send
            | Act::Commit
            | Act::Deliver
            | Act::Report
            | Act::Kb
            | Act::Gate
            | Act::Plan
            | Act::Skill
            | Act::Spawn
            | Act::Mail
            | Act::Ask => false,
        };
        let lacks = self.lacks(agent);
        let given = |effect: &Effect| lacks.iter().all(|(act, _)| *act != effect.act);
        // The run past the sandbox is what `again` says of it, and no
        // statement minted beside that one.
        let again = self.run_again(call).filter(|_| outside);
        let free = |effect: &Effect| effect.act == Act::Run && effect.at == At::Guarded;
        let session = (self.asks_of(call).into_iter())
            .filter(|effect| named(effect) && !guarded_send(effect) && given(effect))
            .filter(|effect| !(again.is_some() && free(effect)))
            .collect();
        if let Some(record) = self.record_at(agent, pos) {
            record.session = session;
            record.again = again;
        }
        let Ok(wants) = self.wants(call) else {
            return false;
        };
        self.permitted(call, &wants).1.word == Decision::Pass
    }

    fn held_at(&self, call: &Call) -> Option<usize> {
        let state = self.agents.get(&call.agent)?;
        state.calls.iter().position(|held| held.call.id == call.id)
    }

    /// Whether `call` passed by a session approval, which may have ended.
    pub(crate) fn passed_by_session(&self, call: &Call) -> bool {
        let state = self.agents.get(&call.agent);
        (self.held_at(call).zip(state))
            .and_then(|(pos, state)| state.calls.get(pos))
            .is_some_and(|held| !held.session.is_empty() || held.again.is_some() || held.yes.left())
    }

    /// What a session approval gave `id` is dropped and read again from the
    /// approvals in force. One that ended takes its yes with it. If the
    /// call now needs the operator's answer before starting, move it back
    /// from `Running` to `Asking` and raise its box (#1429).
    pub(super) fn starting(&mut self, agent: AgentId, id: CallId, out: &mut Vec<Command>) {
        let Some((pos, call)) = self.agents.get(&agent).and_then(|s| {
            let pos = s.calls.iter().position(|h| h.call.id == id)?;
            Some((pos, s.calls.get(pos)?.call.clone()))
        }) else {
            return;
        };
        let ended = self.record(&call).is_some_and(|h| self.ended_since(&h.yes));
        if let Some(record) = self.record_at(agent, pos) {
            if ended {
                record.answers.clear();
                record.answered = false;
                record.yes = approvals::Yes::ended();
            }
            let had =
                !std::mem::take(&mut record.session).is_empty() | record.again.take().is_some();
            if had
                && !(self.covered(&call) && self.answered_by_words(agent, pos, &call))
                && let Some(record) = self.record_at(agent, pos)
            {
                record.yes.lapsed = true;
            }
        }
        if matches!(self.at_start(&call), super::AtStart::Ask)
            && let Some((agent, pos)) = self.running_at(agent, id)
        {
            let wait = self.fresh();
            self.call_step(agent, pos, crate::turn::Input::Reask(id, wait), out);
        }
    }

    /// Every right the box of the call at `pos` asks about that its agent
    /// was not given, in words, each once.
    pub(super) fn lent(&self, agent: AgentId, pos: usize) -> Vec<&'static str> {
        let asked = (self.agents.get(&agent)).and_then(|state| state.calls.get(pos));
        let asked = asked.map_or(&[][..], |held| held.asked.as_slice());
        let mut all: Vec<&str> = (self.lacks(agent).into_iter())
            .filter(|(act, _)| asked.iter().any(|effect| effect.act == *act))
            .map(|(_, what)| what)
            .collect();
        // The network is two acts under one name, and so is publish.
        all.dedup();
        all
    }

    pub(super) fn record_at(&mut self, agent: AgentId, pos: usize) -> Option<&mut Held> {
        (self.agents.get_mut(&agent)).and_then(|state| state.calls.get_mut(pos))
    }

    /// Keep whether a rule asks about the call now being judged; its words
    /// when it does.
    pub(super) fn note_rule(
        &mut self,
        agent: AgentId,
        pos: usize,
        phase: Phase,
        verdict: &Verdict,
    ) -> Option<String> {
        if !matches!(phase, Phase::Judging(..)) {
            return None;
        }
        let asks = verdict.decision == Decision::Ask;
        if let Some(held) = (self.agents.get_mut(&agent)).and_then(|s| s.calls.get_mut(pos)) {
            held.ruled = asks;
        }
        asks.then(|| verdict.reason.clone())
    }

    /// What `call` does: what its tool declared, or for the calls the
    /// engine performs itself, what the engine knows. An `Err` is why the
    /// call cannot be read, and is its refusal.
    pub(super) fn wants(&self, call: &Call) -> Result<Wants, String> {
        if let Some(said) = self.record(call).and_then(|held| held.wants.as_ref()) {
            return said.clone().map(|wants| *wants);
        }
        match call.kind {
            Kind::Spawn => Ok(super::unlisted::spawn_wants(self, call)),
            Kind::Mail => Ok(Wants::one(Act::Mail)),
            Kind::Ask => Ok(Wants::one(Act::Ask)),
            Kind::Read if matches!(call.tool.as_str(), "wait" | "stop" | "hand_over") => {
                Ok(Wants::one(Act::Spawn))
            }
            Kind::Read
            | Kind::Write
            | Kind::Shell
            | Kind::Kb
            | Kind::Skill
            | Kind::Deliver
            | Kind::Publish
            | Kind::Commit
            | Kind::Web
            | Kind::Report
            | Kind::Worktree
            | Kind::Push
            | Kind::Forward => undeclared(call),
        }
    }

    /// What `call` must do, with a folder that has become a work folder
    /// counted as the tree it now is (#1293).
    pub(super) fn musts(&self, call: &Call, wants: &Wants) -> Vec<Want> {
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

    /// What is said about `call` before any yes: what is said of its agent,
    /// what a rule said of it, the web lists and the project's `never`.
    fn said_before(&self, call: &Call) -> Vec<Said> {
        let mut said = self.authority_of(call.agent);
        let held = self.record(call);
        let id = call.id.0;
        // A new worktree is asked about every time (#1294), so it is asked
        // here too: in open that ask is held, as a rule's is.
        if held.is_some_and(|held| held.ruled)
            || (call.kind == Kind::Worktree && !call.args.contains("\"remove\":true"))
        {
            said.push(authority::rule(0, false, id));
        }
        if call.kind == Kind::Web {
            self.web_said(&mut said);
        }
        if call.kind == Kind::Shell {
            approvals::command_rules(&self.standings, call, &mut said);
        }
        if call.kind == Kind::Spawn {
            super::unlisted::push_cross_provider_said(self, call, &mut said);
        }
        said
    }

    /// Whether nobody but the mode speaks of `effect` of `call`: no file,
    /// rule, host or parent. A yes a mode keeps counts only there.
    pub(super) fn unsaid(&self, call: &Call, effect: &Effect) -> bool {
        let said = self.said_before(call);
        authority::decide(&said, effect, !self.no_operator, true).by == By::Nobody
    }

    /// Everything said about `call`: [`Self::said_before`] and the
    /// operator's answers that cover it.
    pub(super) fn said_of(&self, call: &Call) -> Vec<Said> {
        let mut said = self.said_before(call);
        let held = self.record(call);
        let id = call.id.0;
        let answers = held.map(|held| held.answers.as_slice()).unwrap_or_default();
        let session = held.map(|held| held.session.as_slice()).unwrap_or_default();
        let mut covered = self.covered_now(call);
        covered.extend(super::bound::covered_by_bound(self, call));
        said.extend(
            (answers.iter().chain(session).chain(&covered))
                .filter_map(|asked| authority::answer(id, asked, None)),
        );
        said.extend(held.and_then(|held| held.again.clone()));
        said
    }

    /// The web lists as statements: an origin the operator lists is held; a
    /// project's list is a no on every other one; nobody speaks of the rest,
    /// whatever `web = "held"` says of the reach as a whole.
    pub(super) fn web_said(&self, said: &mut Vec<Said>) {
        said.retain(|one| {
            (one.word(), one.by()) != (Word::Hold, By::OwnFile)
                || one.scope().act != Some(Act::Fetch)
        });
        let listed = self.standings.web_operator.iter();
        said.extend(
            listed.map(|origin| authority::own_file(Word::Hold, origin_named(&self.names, origin))),
        );
        let theirs = self.standings.web_project.as_deref();
        said.extend(
            theirs.and_then(|listed| authority::project(Word::No, unlisted(&self.names, listed))),
        );
    }

    /// Whether a rule of this project asks about `call`.
    pub(super) fn ruled(&self, call: &Call) -> bool {
        self.record(call).is_some_and(|held| held.ruled)
    }

    /// What of `call` a session approval of folders, of a branch or of the
    /// network covers: those live as statements while the approval is in
    /// force.
    pub(super) fn covered_now(&self, call: &Call) -> Vec<Effect> {
        // A session approval never answers a rule that asks.
        if self.record(call).is_some_and(|held| held.ruled) {
            return Vec::new();
        }
        let folders = self.stands(Reach::Folders) == Standing::Ask && self.folders_covered(call);
        let branch = matches!(call.kind, Kind::Commit | Kind::Forward) && self.branch_covered(call);
        let network = self.network_kept();
        if !folders && !branch && !network {
            return Vec::new();
        }
        let wants = self.wants(call).unwrap_or_default();
        // Nor what the agent was not given: that yes is for one call.
        let lacks = self.lacks(call.agent);
        // And the network a call would use, as a checker's of `kb` (#1280).
        let used = (wants.would.iter()).filter(|want| want.act == Act::Reach);
        (wants.must.iter().chain(used))
            .filter(|want| lacks.iter().all(|(act, _)| *act != want.act))
            .map(|want| (reach_of(want), want.effect(&self.names, call.id.0)))
            .filter(|(reach, made)| match reach {
                Some(Reach::Folders) => folders && made.act == authority::Act::Read,
                Some(Reach::Commit) => branch && self.unsaid(call, made),
                Some(Reach::Network) => {
                    network && made.act == authority::Act::Reach && self.unsaid(call, made)
                }
                _ => false,
            })
            .map(|(_, made)| made)
            .collect()
    }

    /// Core's `permit` over what `call` must do and would also use, as
    /// everything said stands now.
    pub(super) fn permitted(&self, call: &Call, wants: &Wants) -> (Vec<Want>, Permitted) {
        let musts = self.musts(call, wants);
        let made = |want: &Want| want.effect(&self.names, call.id.0);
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
            .map(|want| want.effect(&self.names, call.id.0))
            .collect()
    }
}

#[cfg(not(test))]
fn undeclared(call: &Call) -> Result<Wants, String> {
    Err(format!(
        "not run: no tool named `{}` said what this call does",
        call.tool
    ))
}

/// In this crate's own tests no tool says what a call does: the fixture
/// stands in for them.
#[cfg(test)]
fn undeclared(call: &Call) -> Result<Wants, String> {
    Ok(super::tests::declared::of(call))
}
