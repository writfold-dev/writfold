//! The calls of one model step: opened, moved, released in order and
//! closed, each decision the batch kernel's (#523).
use super::{Engine, Held, turns::Refused};
use crate::{
    event::{Command, Released, View, Wanted},
    id::{AgentId, CallId, Consult},
    site::{Site, Verdict},
    tool::{Call, Kind, Outcome, Status},
    turn::{self, Ended, Phase},
};
use writfold_core::native::approval::Mode;
use writfold_core::{
    guard::Decision,
    native::{
        batch::{self, Batch, Slot},
        grants,
    },
};

/// The batch kernel's input and answer, named apart from the turn's.
use batch::{Input as BatchInput, Output as BatchOutput};

use super::report::{How, Release};
/// The trailer of a call that was running when its turn was interrupted.
use super::{STOPPED_READ, UNCERTAIN};

/// How many calls one model step may hold (`batch_bounded`).
const LIMIT: usize = batch::MAX_CALLS;

impl Engine {
    /// A response asked for these calls: they are one step.
    pub(crate) fn asked(&mut self, agent: AgentId, wanted: Vec<Wanted>, out: &mut Vec<Command>) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        if state.turn.phase != Phase::Model {
            return;
        }
        let (next, output) = batch::step(state.batch, BatchInput::Open(wanted.len()), LIMIT);
        match output {
            BatchOutput::Opened => {
                state.batch = next;
                state.sharing = (state.budget.fuel, spawns(&wanted));
            }
            BatchOutput::Oversized => {
                let text = format!(
                    "the step asked for {} calls; at most {LIMIT} are allowed and none was run",
                    wanted.len()
                );
                state.released.push(Released::Note {
                    source: "batch".to_owned(),
                    text: text.clone(),
                });
                // Each item of the rejected step is a refusal the model
                // is told of: it has a call id and a released line.
                for want in &wanted {
                    state.tally.refuse();
                    self.next_call = self.next_call.saturating_add(1);
                    out.push(Command::Release(Release {
                        agent,
                        call: CallId(self.next_call),
                        kind: want.kind,
                        how: How::Refused,
                    }));
                }
                out.push(Command::Show(View::Notice { agent, text }));
                self.request(agent, out);
                return;
            }
            BatchOutput::Reject
            | BatchOutput::Call(_)
            | BatchOutput::Answered(_)
            | BatchOutput::Release(_)
            | BatchOutput::Wait
            | BatchOutput::End(_)
            | BatchOutput::Request => return,
        }
        let mut ids = Vec::new();
        for want in wanted {
            self.next_call = self.next_call.saturating_add(1);
            let id = CallId(self.next_call);
            self.owners.insert(id, agent);
            ids.push(id);
            if let Some(state) = self.agents.get_mut(&agent) {
                state.calls.push(Held {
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
                    answered: false,
                    ruled: false,
                    asked: Vec::new(),
                    answers: Vec::new(),
                    wants: want.wants,
                    deadline: None,
                });
            }
        }
        for (pos, id) in ids.into_iter().enumerate() {
            let wait = self.fresh();
            self.call_step(agent, pos, turn::Input::Wants(id, wait), out);
        }
    }

    /// Something happened to the call at `pos`: the batch kernel answers.
    pub(crate) fn call_step(
        &mut self,
        agent: AgentId,
        pos: usize,
        input: turn::Input,
        out: &mut Vec<Command>,
    ) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        let running = running(state.batch, &state.calls);
        let (next, output) = batch::step(state.batch, BatchInput::Call(pos, input), LIMIT);
        if output == BatchOutput::Reject {
            return;
        }
        if let BatchOutput::End(how) = output {
            self.close(agent, how, running, out);
            return;
        }
        state.batch = next;
        if let Some(held) = state.calls.get_mut(pos) {
            held.deadline = None;
        }
        self.carry_call(agent, pos, output, out);
    }

    /// Carry out one answer about a call.
    fn carry_call(
        &mut self,
        agent: AgentId,
        pos: usize,
        output: BatchOutput,
        out: &mut Vec<Command>,
    ) {
        match output {
            BatchOutput::Call(turn::Output::Judge(_, wait) | turn::Output::Record(_, wait)) => {
                if let Some(site) = self.call_site(agent, pos) {
                    self.consult(agent, Some(pos), site, wait, out);
                }
            }
            BatchOutput::Call(turn::Output::AskOperator(call, wait)) => {
                self.raise(agent, pos, call, wait, out);
            }
            BatchOutput::Call(turn::Output::Dispatch(_)) => self.dispatch(agent, pos, out),
            BatchOutput::Answered(_) => {
                self.show_answered(agent, pos, out);
                self.pump(agent, out);
            }
            // Everything else is the batch's own, never a call's.
            BatchOutput::Call(_)
            | BatchOutput::Reject
            | BatchOutput::Opened
            | BatchOutput::Oversized
            | BatchOutput::Release(_)
            | BatchOutput::Wait
            | BatchOutput::Request
            | BatchOutput::End(_) => {}
        }
    }

    /// Release what is answered, in call order, and ask the model again
    /// once every call of the step was answered and released.
    fn pump(&mut self, agent: AgentId, out: &mut Vec<Command>) {
        loop {
            let Some(state) = self.agents.get_mut(&agent) else {
                return;
            };
            let (next, output) = batch::step(state.batch, BatchInput::Next, LIMIT);
            match output {
                BatchOutput::Release(call) => {
                    state.batch = next;
                    self.release(agent, call, out);
                }
                BatchOutput::Request => {
                    state.batch = next;
                    state.calls.clear();
                    self.request(agent, out);
                    return;
                }
                BatchOutput::Reject
                | BatchOutput::Opened
                | BatchOutput::Oversized
                | BatchOutput::Call(_)
                | BatchOutput::Answered(_)
                | BatchOutput::Wait
                | BatchOutput::End(_) => return,
            }
        }
    }

    /// The operator's interrupt, or the end of the agent's requests.
    pub(crate) fn interrupt(&mut self, agent: AgentId, out: &mut Vec<Command>) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        if state.batch.size == 0 {
            self.advance(agent, turn::Input::Interrupt, out);
            return;
        }
        let running = running(state.batch, &state.calls);
        let (_, output) = batch::step(state.batch, BatchInput::Interrupt, LIMIT);
        if let BatchOutput::End(how) = output {
            self.close(agent, how, running, out);
        }
    }

    /// The step is over for good: the calls that were running are told to
    /// stop (their effect is not known, #529) and the turn ends.
    fn close(&mut self, agent: AgentId, how: Ended, running: Vec<Call>, out: &mut Vec<Command>) {
        // Read while the engine still holds what each tool declared.
        let running: Vec<(Call, Vec<crate::standings::Reach>)> = (running.into_iter())
            .map(|call| {
                let reached = self.reaches_of(&call);
                (call, reached)
            })
            .collect();
        self.leave(agent, out);
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        state.batch = batch::empty();
        state.turn = crate::turn::IDLE;
        state.deadline = None;
        for (held, reached) in running {
            let unsure = super::report::unsettled(&held, &reached);
            state.tally.stop(unsure);
            out.push(Command::Release(Release {
                agent,
                call: held.id,
                kind: held.kind,
                how: if unsure { How::Stopped } else { How::Cut },
            }));
            out.push(Command::Show(View::CallFinished {
                call: held.id,
                status: Status::Error,
                trailer: if unsure { UNCERTAIN } else { STOPPED_READ }.to_owned(),
                did: Vec::new(),
            }));
            state.stopped.push((held.clone(), unsure));
            // Spawn and mail have no process: the children end by the
            // cascade, and mail is posted at once.
            if !matches!(held.kind, Kind::Spawn | Kind::Mail | Kind::Ask) {
                out.push(Command::Cancel { call: held });
            }
        }
        self.ended(agent, how, out);
    }

    /// Every call whose site passed its deadline is undecided.
    pub(crate) fn expire_calls(&mut self, agent: AgentId, out: &mut Vec<Command>) {
        let now = self.now_ms;
        let due: Vec<usize> = self
            .agents
            .get(&agent)
            .map(|state| {
                (state.calls.iter().enumerate())
                    .filter(|(_, held)| held.deadline.is_some_and(|at| at <= now))
                    .map(|(pos, _)| pos)
                    .collect()
            })
            .unwrap_or_default();
        for pos in due {
            let (Some(site), Some(wait)) = (self.call_site(agent, pos), self.wait_at(agent, pos))
            else {
                continue;
            };
            let verdict = Verdict::expired(site);
            let judging = matches!(
                self.agents.get(&agent).and_then(|s| s.batch.slots.get(pos)),
                Some(Slot::Live(Phase::Judging(..)))
            );
            let call = self
                .agents
                .get(&agent)
                .and_then(|s| s.calls.get(pos))
                .map(|h| h.call.id);
            if judging && let Some(id) = call {
                self.explain(agent, site, Refused::Call(id, pos), verdict, out);
            } else {
                out.push(Command::Show(View::Refused {
                    agent,
                    call: None,
                    site,
                    reason: verdict.reason,
                    fix: None,
                    head: None,
                    parts: None,
                }));
            }
            self.call_step(agent, pos, turn::Input::Expired(wait), out);
        }
    }

    /// Keep whether a rule asks about the call now being judged; its words
    /// when it does.
    fn note_rule(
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

    /// A site that itself says `ask` at pre-tool says something is owed
    /// and was refused twice: the request is of kind `owed`, and the
    /// reason and next step are kept for the box.
    fn note_owed(&mut self, agent: AgentId, pos: usize, phase: Phase, verdict: &Verdict) {
        if !matches!(phase, Phase::Judging(..)) || verdict.decision != Decision::Ask {
            return;
        }
        if let Some(held) = (self.agents.get_mut(&agent)).and_then(|s| s.calls.get_mut(pos)) {
            held.owed = Some((verdict.reason.clone(), verdict.fix.clone()));
        }
    }

    /// A site answered about a call. False when no call waits on it.
    pub(crate) fn verdict_call(
        &mut self,
        agent: AgentId,
        site: Site,
        consult: Consult,
        call: Option<CallId>,
        verdict: &Verdict,
        out: &mut Vec<Command>,
    ) -> bool {
        let Some(state) = self.agents.get(&agent) else {
            return false;
        };
        let size = state.batch.size;
        let Some(pos) = (0..size).find(|&at| self.wait_at(agent, at) == Some(consult)) else {
            return false;
        };
        let Some(Slot::Live(phase)) = state.batch.slots.get(pos).copied() else {
            return false;
        };
        let id = state.calls.get(pos).map(|held| held.call.id);
        if self.call_site(agent, pos) != Some(site) || call != id {
            return true;
        }
        // A call whose effect the agent does not hold is denied whatever
        // the site said (`call_within_grants`).
        let narrowed = match (phase, self.agents.get(&agent)) {
            (Phase::Judging(..), Some(state)) => state.calls.get(pos).map(|held| {
                let effect = super::effect::of(&held.call);
                (
                    grants::within(verdict.decision, self.held_for(agent, effect), effect),
                    effect,
                )
            }),
            _ => None,
        };
        let denied;
        let verdict = match narrowed {
            Some((decision, effect)) if decision != verdict.decision => {
                denied = Verdict {
                    decision,
                    reason: format!("{effect:?} is not granted to this agent"),
                    fix: None,
                    parts: None,
                    ..verdict.clone()
                };
                &denied
            }
            _ => verdict,
        };
        let ruled = self.note_rule(agent, pos, phase, verdict);
        let needed = self.needed_at(agent, pos, phase, verdict);
        self.note_owed(agent, pos, phase, verdict);
        let verdict = needed.as_ref().unwrap_or(verdict);
        let passed = verdict.decision == Decision::Pass;
        let open = self.mode() == Mode::Open;
        if let Some(why) = ruled.filter(|_| passed && open) {
            let text = format!("a rule asked about this call ({why}); open let it through");
            out.push(Command::Show(View::Notice { agent, text }));
        }
        let input = match phase {
            Phase::Judging(_, wait) => turn::Input::Judged(wait, verdict.decision),
            Phase::Settling(done, _) if passed => {
                if let Some(held) = self
                    .agents
                    .get_mut(&agent)
                    .and_then(|s| s.calls.get_mut(pos))
                    && let Some(outcome) = held.outcome.as_mut()
                {
                    outcome.receipt.record = verdict.record.clone();
                }
                turn::Input::Recorded(done)
            }
            // A result that could not be recorded is withheld.
            Phase::Settling(_, wait) => turn::Input::Expired(wait),
            Phase::Idle
            | Phase::Opening(_)
            | Phase::Model
            | Phase::Asking(..)
            | Phase::Running(_)
            | Phase::Stopping(_) => {
                return true;
            }
        };
        self.inject(agent, verdict, out);
        // A call that asks is not refused: it waits, and whoever settles the
        // request says how. Kept as a refusal, it would be what the model is
        // given in place of an approved call's result.
        let asks = matches!(phase, Phase::Judging(..)) && verdict.decision == Decision::Ask;
        if !passed && !asks {
            let refused = match (phase, id) {
                (Phase::Judging(..), Some(id)) => Refused::Call(id, pos),
                _ => Refused::Other,
            };
            self.explain(agent, site, refused, verdict.clone(), out);
        }
        self.call_step(agent, pos, input, out);
        true
    }

    /// A tool returned: its call is the one running.
    pub(crate) fn returned(&mut self, call: CallId, outcome: Outcome, out: &mut Vec<Command>) {
        // The owner is looked up, not found by a scan of every agent.
        let found = self
            .owners
            .get(&call)
            .and_then(|id| self.running_at(*id, call));
        let Some((agent, pos)) = found else {
            // A late result (after an interrupt) is history, never released.
            let agent = self.owners.get(&call).copied().unwrap_or(AgentId::MAIN);
            out.push(Command::Show(View::Notice {
                agent,
                text: format!("a late result of call {} was kept and not released", call.0),
            }));
            return;
        };
        if let Some(held) = self
            .agents
            .get_mut(&agent)
            .and_then(|s| s.calls.get_mut(pos))
        {
            held.outcome = Some(outcome);
        }
        self.made_worktree(agent, pos, out);
        let wait = self.fresh();
        self.call_step(agent, pos, turn::Input::Returned(call, wait), out);
    }
}

/// How many of a step's calls start a child: they share what is left (#525).
fn spawns(wanted: &[Wanted]) -> u64 {
    let spawns = wanted.iter().filter(|want| want.kind == Kind::Spawn);
    u64::try_from(spawns.count()).unwrap_or(u64::MAX)
}

/// The calls of a batch that are running.
pub(super) fn running(batch: Batch, calls: &[Held]) -> Vec<Call> {
    (0..batch.size)
        .filter(|&at| matches!(batch.slots.get(at), Some(Slot::Live(Phase::Running(_)))))
        .filter_map(|at| calls.get(at).map(|held| held.call.clone()))
        .collect()
}
