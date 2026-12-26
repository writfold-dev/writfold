//! The operator queue (#546). Requests to the operator wait in one queue;
//! the box shows one tab for each (#966), the first first (`Command::Ask`).
//! An answer is an event that names its request and takes that one,
//! wherever it stands ([`asked::takes`], proved); a late answer, a second
//! answer or an answer for other bytes changes nothing
//! (`AnswerIsNamed` in `spec/HarnessAsk.tla`). A request is raised at the
//! back ([`asked::raise_at`]); it leaves the queue by its answer, by its
//! agent's end ([`asked::keeps`]) or at its deadline, and never reaches the
//! front because another was raised (`FrontStable`).
//! Which call a request answers, and what an answer does to it, are the
//! turn kernel's (`Input::Answered`). A session approval is held in
//! memory only: it is recorded with its answer, used through
//! [`approval::covers`], and gone after a resume (`ResumeHoldsNothing`).
//! An approval of folders (#981, [`super::approvals::folders`]) is not one
//! of those: a resume replays its answer and keeps it.
use super::approvals::web_cover::{session_words, shown_words};
use super::{Engine, effect::gate, turns::Refused};
/// The rungs a call can reach for, apart from the held `Reach`.
use crate::{
    event::{Answer, Closure, Command, Event, View},
    id::{AgentId, CallId, Consult, RequestId},
    site::Verdict,
    tool::{Call, Status},
    turn::{self, Phase},
};
use writfold_core::guard::Decision;
use writfold_core::native::{approval::Reach, asked, batch::Slot, grants};

const MIN_WORDS: usize = 2;

/// One request to the operator.
#[derive(Debug)]
pub(crate) struct Open {
    pub request: RequestId,
    pub agent: AgentId,
    pub call: Call,
    pub consult: Consult,
    pub deadline: Option<u64>,
    /// The question, when the request is an `ask` call's (#549): the call
    /// is then running, not asking, and the answer is its result.
    pub question: Option<crate::question::Question>,
    /// A way out (#456): no call waits on it; the host carries it out.
    pub detached: bool,
    /// The box asked for the network of the session (#1297): a yes for the
    /// session answers that and nothing else.
    pub network: bool,
}

/// One session approval: the leading words of a command, for a reach.
#[derive(Debug)]
pub(crate) struct Approval {
    pub id: u64,
    pub reach: Reach,
    pub words: Vec<String>,
    pub digest: String,
}

impl Engine {
    /// A request waits at most this long for the operator (`ask.wait_s`).
    pub fn with_ask_wait(mut self, wait_ms: Option<u64>) -> Self {
        self.ask_wait_ms = wait_ms;
        self
    }

    /// The host's digest of a call: what the box shows and an approval
    /// names. The engine only compares digests for equality.
    pub fn with_digest(mut self, digest: crate::digest::Digest) -> Self {
        self.digest = crate::digest::Digester(digest);
        self
    }

    /// There is no operator: a call that would ask is refused.
    pub fn without_operator(mut self) -> Self {
        self.no_operator = true;
        self
    }

    /// A call's verdict was `ask`: raise a request to the operator, or
    /// answer it at once from a session approval or for want of an
    /// operator.
    pub(crate) fn raise(
        &mut self,
        agent: AgentId,
        pos: usize,
        call: CallId,
        consult: Consult,
        out: &mut Vec<Command>,
    ) {
        let Some((held, owed)) = self
            .agents
            .get(&agent)
            .and_then(|state| state.calls.get(pos))
            .map(|held| (held.call.clone(), held.owed.clone()))
        else {
            return;
        };
        if !self.may_ask_for(&held) {
            let (reason, fix) = self.may_not_ask(&held);
            self.refuse_call(agent, pos, &reason, &fix, out);
            self.settle_call(agent, pos, consult, false, out);
            return;
        }
        // An approval of something else meets nothing owed.
        if owed.is_none() && self.covered(&held) && self.answered_by_words(agent, pos, &held) {
            out.push(Command::Show(View::Notice {
                agent,
                text: format!("call {} is covered by a session approval", call.0),
            }));
            self.settle_call(agent, pos, consult, true, out);
            return;
        }
        if self.no_operator {
            let reason = "it needs the operator's approval and there is no operator";
            self.refuse_call(agent, pos, reason, "none without an operator", out);
            self.settle_call(agent, pos, consult, false, out);
            return;
        }
        self.note_asks(agent, pos, &held);
        let lent = self.lent(agent, pos);
        let detail = self.boxed(agent, &held, owed.clone(), &lent);
        self.next_request = self.next_request.saturating_add(1);
        let request = RequestId(self.next_request);
        let at = asked::raise_at(self.asks.len()).min(self.asks.len());
        self.asks.insert(
            at,
            Open {
                request,
                agent,
                call: held.clone(),
                consult,
                deadline: self
                    .ask_wait_ms
                    .map(|wait| self.now_ms.saturating_add(wait)),
                question: None,
                detached: false,
                network: detail.network,
            },
        );
        out.push(Command::Show(View::Asked {
            request,
            agent,
            call,
            place: at,
            tool: held.tool.clone(),
            subject: held.subject.clone(),
            // A session approval exists for the network and for no sandbox
            // at all; anything else is approved once.
            argv: self
                .held_reach(&held)
                .filter(|_| owed.is_none() && lent.is_empty() && !detail.network)
                .and_then(|_| session_words(&held))
                // A model on no list, which a yes may write into the
                // operator's file.
                .or_else(|| {
                    let model = self.unlisted(&held).filter(|_| owed.is_none());
                    model.map(|model| vec![model.id])
                }),
            question: None,
            detail: Box::new(detail),
        }));
    }

    /// The operator answered a request.
    pub(crate) fn operator_answer(&mut self, given: Event, out: &mut Vec<Command>) {
        let Event::OperatorAnswer {
            request,
            answer,
            words,
            said,
            folders,
            digest,
        } = given
        else {
            return;
        };
        // An answer takes the request it names, and only if that request
        // is a permission whose call is the one the box showed: an answer
        // for other bytes changes nothing.
        let Some(at) = self.asks.iter().position(|open| {
            let fits = open.question.is_none() && self.digest.of(&open.call) == digest;
            asked::takes(open.request.0, request.0, fits)
        }) else {
            return;
        };
        let open = self.asks.remove(at);
        out.push(Command::Show(View::Closed {
            request,
            how: Closure::Answered,
            answer: Some((answer, said.clone())),
        }));
        let Some(pos) = self.asking_pos(open.agent, open.consult) else {
            return;
        };
        let allowed = answer != Answer::Refuse;
        let owed = (self.agents.get(&open.agent))
            .and_then(|state| state.calls.get(pos))
            .is_some_and(|held| held.owed.is_some());
        let once = owed || !self.lent(open.agent, pos).is_empty();
        self.kept_yes(&open, (answer, words, folders), once, out);
        if answer == Answer::Once {
            self.next_approval = self.next_approval.saturating_add(1);
            let reaches = self.reaches_of(&open.call);
            let digest = self.digest.of(&open.call);
            let detail = crate::detail::of_reaching(&open.call, digest, &reaches);
            self.once.push(crate::event::Granted {
                id: self.next_approval,
                once: true,
                reach: detail.rung,
                words: open.call.subject.clone(),
                digest: detail.digest,
            });
            self.show_approvals(out);
        }
        if !allowed {
            let reason = match said.filter(|text| !text.trim().is_empty()) {
                Some(text) => {
                    format!("the operator refused it and said: {text:?} (the operator's words)")
                }
                None => "the operator refused it".to_owned(),
            };
            self.refuse_call(
                open.agent,
                pos,
                &reason,
                "ask the operator for another way",
                out,
            );
        }
        if let Some(held) =
            (self.agents.get_mut(&open.agent)).and_then(|state| state.calls.get_mut(pos))
        {
            held.answered = allowed;
            if allowed {
                held.answers.append(&mut held.asked);
            }
        }
        self.settle_call(open.agent, pos, open.consult, allowed, out);
    }

    /// What a yes of `answer` leaves standing for the session. `once`:
    /// there is no session form of an owed step, nor of what the agent was
    /// not given.
    fn kept_yes(
        &mut self,
        open: &Open,
        (answer, words, folders): (Answer, usize, bool),
        once: bool,
        out: &mut Vec<Command>,
    ) {
        // A yes to the box of the network names no words.
        if answer == Answer::Session && open.network && words == 0 {
            self.remember_network(&open.call, out);
        } else if answer == Answer::Session && !once {
            self.remember_branch(&open.call, out);
            self.remember(&open.call, words, out);
        }
        if folders && answer != Answer::Refuse && !once {
            self.keep_work(&open.call, out);
            self.keep(&open.call, out);
            self.list_model(&open.call);
        }
    }

    /// The session resumed: nothing that waited for the operator is shown
    /// again and no approval by words is in force; folders are kept.
    pub(crate) fn resumed(&mut self, out: &mut Vec<Command>) {
        super::resumed::owed(self.agents.values_mut());
        for open in std::mem::take(&mut self.asks) {
            out.push(Command::Show(View::Closed {
                request: open.request,
                how: Closure::Resumed,
                answer: None,
            }));
        }
        if !self.approvals.is_empty() || !self.commits.is_empty() {
            self.approvals.clear();
            self.commits.clear();
            self.show_approvals(out);
        }
    }

    /// Requests whose wait has passed their deadline are refused.
    pub(crate) fn expire_asks(&mut self, out: &mut Vec<Command>) {
        let now = self.now_ms;
        let late: Vec<RequestId> = (self.asks.iter())
            .filter(|open| open.deadline.is_some_and(|at| at <= now))
            .map(|open| open.request)
            .collect();
        for request in late {
            let Some(at) = self.asks.iter().position(|open| open.request == request) else {
                continue;
            };
            let open = self.asks.remove(at);
            out.push(Command::Show(View::Closed {
                request,
                how: Closure::Expired,
                answer: None,
            }));
            if open.question.is_some() {
                let text = "unanswered: the operator did not answer in time".to_owned();
                self.returned(open.call.id, super::agents::report(Status::Ok, text), out);
                continue;
            }
            let Some(pos) = self.asking_pos(open.agent, open.consult) else {
                continue;
            };
            self.refuse_call(
                open.agent,
                pos,
                "the operator did not answer in time",
                "ask again, or set ask.wait_s higher",
                out,
            );
            self.settle_call(open.agent, pos, open.consult, false, out);
        }
    }

    /// After every event: drop what no longer waits, and command the
    /// request that is now in front.
    pub(crate) fn tidy_asks(&mut self, out: &mut Vec<Command>) {
        let gone: Vec<AgentId> = self
            .agents
            .keys()
            .copied()
            .filter(|agent| {
                self.asks.iter().any(|open| open.agent == *agent)
                    && !self
                        .asks
                        .iter()
                        .any(|open| open.agent == *agent && self.waits(open))
            })
            .collect();
        let mut withdrawn: Vec<RequestId> = Vec::new();
        for agent in gone {
            // The agent's turn ended: its requests go and the rest keep
            // their order (`withdraw_only_theirs`).
            self.asks.retain(|open| {
                let stays = asked::keeps(u64::from(open.agent.0), u64::from(agent.0));
                if !stays {
                    withdrawn.push(open.request);
                }
                stays
            });
        }
        // A request whose call no longer asks (it was interrupted or
        // answered some other way) is stale, too.
        let stale: Vec<RequestId> = (self.asks.iter())
            .filter(|open| !self.waits(open))
            .map(|open| open.request)
            .collect();
        self.asks.retain(|open| !stale.contains(&open.request));
        withdrawn.extend(stale);
        for request in withdrawn {
            out.push(Command::Show(View::Closed {
                request,
                how: Closure::Withdrawn,
                answer: None,
            }));
        }
        let front = self.asks.first().map(|open| open.request);
        if front != self.lit {
            self.lit = front;
            if let Some(open) = self.asks.first() {
                out.push(Command::Ask {
                    request: open.request,
                    agent: open.agent,
                    call: open.call.clone(),
                    place: (1, self.asks.len()),
                });
            }
        }
    }

    /// The session approvals in force, as words.
    pub fn approvals(&self) -> Vec<(u64, String)> {
        (self.approvals.iter())
            .map(|held| (held.id, shown_words(&held.words)))
            .collect()
    }

    /// The requests waiting for the operator, in order, the first shown.
    pub fn waiting(&self) -> Vec<RequestId> {
        self.asks.iter().map(|open| open.request).collect()
    }

    pub(super) fn show_approvals(&self, out: &mut Vec<Command>) {
        out.push(Command::Show(View::Approvals {
            held: self.granted(),
        }));
    }

    /// Record a session approval of the leading words of the call's
    /// command. A command that is not one plain argv, or has fewer words
    /// than a prefix needs, is allowed this once only.
    fn remember(&mut self, call: &Call, words: usize, out: &mut Vec<Command>) {
        let (Some(all), Some(reach)) = (session_words(call), self.held_reach(call)) else {
            return;
        };
        if all.len() < MIN_WORDS {
            return;
        }
        let take = words.clamp(MIN_WORDS, all.len());
        let prefix: Vec<String> = all.into_iter().take(take).collect();
        self.next_approval = self.next_approval.saturating_add(1);
        self.approvals.push(Approval {
            id: self.next_approval,
            reach,
            words: prefix,
            digest: self.digest.of(call),
        });
        self.show_approvals(out);
    }

    /// Whether the call a request is about still waits for it: a permission
    /// request's call is asking, a question's is running.
    pub(super) fn waits(&self, open: &Open) -> bool {
        open.detached
            || match open.question {
                Some(_) => self.is_running(open.agent, open.call.id),
                None => self.asking_pos(open.agent, open.consult).is_some(),
            }
    }

    /// The position of the call of this agent that waits for the operator
    /// under this token.
    fn asking_pos(&self, agent: AgentId, consult: Consult) -> Option<usize> {
        let state = self.agents.get(&agent)?;
        (0..state.batch.size).find(|&at| {
            matches!(
                state.batch.slots.get(at),
                Some(Slot::Live(Phase::Asking(_, wait))) if *wait == consult
            )
        })
    }

    fn settle_call(
        &mut self,
        agent: AgentId,
        pos: usize,
        consult: Consult,
        allowed: bool,
        out: &mut Vec<Command>,
    ) {
        self.call_step(agent, pos, turn::Input::Answered(consult, allowed), out);
    }

    /// Whether `agent` may raise a request for `call`'s effect: only an
    /// effect inside its askable set (`request_within_askable`, #552).
    pub(super) fn may_ask(&self, agent: AgentId, effect: grants::Effect) -> bool {
        let askable = self
            .agents
            .get(&agent)
            .map_or(super::NO_GRANTS, |a| a.askable);
        grants::request_within(Decision::Ask, askable, effect) == Decision::Ask
    }

    /// What the model reads as the call's result, and what the operator sees.
    fn refuse_call(
        &mut self,
        agent: AgentId,
        pos: usize,
        reason: &str,
        fix: &str,
        out: &mut Vec<Command>,
    ) {
        let Some(held) = self
            .agents
            .get(&agent)
            .and_then(|state| state.calls.get(pos))
        else {
            return;
        };
        let (id, site) = (held.call.id, gate(held));
        // A refused `outside` call that named folders has a smaller rung.
        let smaller = crate::rung::next(&held.call.args);
        let fix = smaller.as_deref().unwrap_or(fix);
        self.explain(
            agent,
            site,
            Refused::Call(id, pos),
            Verdict::deny(reason, fix),
            out,
        );
    }
}
