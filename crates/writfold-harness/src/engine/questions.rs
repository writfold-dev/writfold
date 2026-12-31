//! Auto and confirm (#550) share this file: what a call needs of the
//! operator before it runs. Auto asks only what the standings say and
//! `outside` always; confirm also asks before a change. The kernels are
//! Core's: `approval::standing` and `authority::decide` / `authority::permit`,
//! proved; a rule's deny stays a deny and with no operator a question is a
//! refusal.
//! The `ask` tool in the engine (#549). A call of kind `ask` is judged at
//! pre-tool like any other; dispatching it raises a request to the
//! operator on the same queue as a permission (#546). The operator is the
//! tool's worker: the call stays running while the box is open, and the
//! answer is its result, recorded at post-tool and released like any.
use super::refusals::refused;
use super::{Engine, ask::Open, turns::Refused};
use crate::did::Did;
use crate::event::Count;
use crate::standings::{Reach, Standings};
use crate::turn::Phase;
use crate::{event::Event, site::Verdict};
use crate::{
    event::{Closure, Command, View},
    id::{AgentId, CallId, Consult, RequestId},
    question::{Choice, Question},
    tool::{Call, Coverage, Kept, Kind, Status},
};
use writfold_core::native::asked;

/// The words of a command, or none when it is not one plain argv: any
/// quoting, expansion, redirection, pipe, list, glob or newline makes it
/// more than a word list.
pub fn argv(call: &Call) -> Option<Vec<String>> {
    if call.kind != Kind::Shell {
        return None;
    }
    crate::argv::words(&call.subject)
}

impl Engine {
    /// Dispatch an `ask` call: refuse a malformed one whole, answer at once
    /// when there is no operator, or raise the request.
    pub(crate) fn question(&mut self, call: &Call, out: &mut Vec<Command>) {
        let said = |text: &str| super::agents::report(Status::Ok, text.to_owned());
        let Some(question) = Question::parse(&call.subject, &call.args) else {
            let text = "ask: the call's arguments are not a question".to_owned();
            return self.returned(call.id, super::agents::report(Status::Error, text), out);
        };
        if question.grant {
            let text = "ask: only the host asks the operator to widen what commands see".to_owned();
            return self.returned(call.id, super::agents::report(Status::Error, text), out);
        }
        if let Some(flaw) = question.flaw() {
            let outcome = super::agents::report(Status::Error, format!("ask: {flaw}"));
            return self.returned(call.id, outcome, out);
        }
        if !self.may_ask(call.agent, writfold_core::native::authority::Act::Ask) {
            let text = "ask: this agent may not ask the operator; no request was raised";
            return self.returned(
                call.id,
                super::agents::report(Status::Error, text.to_owned()),
                out,
            );
        }
        if self.no_operator {
            return self.returned(call.id, said("unanswered: no operator"), out);
        }
        if question.claim && !self.goal_claim(call.agent) {
            let text = "no goal claims left before the operator's next prompt";
            return self.returned(
                call.id,
                super::agents::report(Status::Error, text.to_owned()),
                out,
            );
        }
        self.next_request = self.next_request.saturating_add(1);
        let request = RequestId(self.next_request);
        let at = asked::raise_at(self.asks.len()).min(self.asks.len());
        let deadline = (self.ask_wait_ms).map(|wait| self.now_ms.saturating_add(wait));
        self.asks.insert(
            at,
            Open {
                request,
                agent: call.agent,
                call: call.clone(),
                consult: Consult(0),
                deadline,
                question: Some(question.clone()),
                detached: false,
                network: false,
            },
        );
        out.push(Command::Show(View::Asked {
            request,
            agent: call.agent,
            call: call.id,
            place: at,
            tool: call.tool.clone(),
            subject: call.subject.clone(),
            argv: None,
            question: Some(question),
            detail: Box::default(),
        }));
    }

    /// The request that waits for the operator's word on their goal: the
    /// box of the model's claim, when one is open.
    pub fn claiming(&self) -> Option<RequestId> {
        let claim =
            |open: &&super::ask::Open| (open.question.as_ref()).is_some_and(|asked| asked.claim);
        self.asks.iter().find(claim).map(|open| open.request)
    }

    /// The operator answered a question. The request the answer names is
    /// taken (`answer_takes_only_the_named`), and only with a choice it
    /// offered; anything else changes nothing.
    pub(crate) fn operator_chose(
        &mut self,
        request: RequestId,
        choice: &Choice,
        out: &mut Vec<Command>,
    ) {
        let Some(at) = self.asks.iter().position(|open| {
            let fits = (open.question.as_ref()).is_some_and(|question| question.accepts(choice));
            asked::takes(open.request.0, request.0, fits)
        }) else {
            return;
        };
        let open = self.asks.remove(at);
        out.push(Command::Show(View::Closed {
            request,
            how: Closure::Answered,
            answer: None,
        }));
        let Some(question) = open.question else {
            return;
        };
        if question.claim {
            let yes = matches!(choice, Choice::Picks(picks) if picks.as_slice() == [1]);
            self.goal_answer(yes);
        }
        if open.detached {
            if let Choice::Picks(picks) = choice
                && let Some(label) = picks
                    .first()
                    .and_then(|pick| question.options.get(pick.saturating_sub(1)))
            {
                out.push(Command::Settle {
                    about: question.text.clone(),
                    label: label.0.clone(),
                });
            }
            return;
        }
        let text = question.result(choice, request.0);
        let mut outcome = super::agents::report(Status::Ok, text);
        // The operator's answer is the whole of what the call asked; a
        // dismissal answers nothing, so its coverage stays unknown. The
        // source is the request, not the question's words.
        outcome.receipt.source = Some(format!("operator:ask#{}", request.0));
        outcome.did = vec![if *choice == Choice::Dismissed {
            Did::Unanswered
        } else {
            outcome.receipt.coverage = Coverage::Whole;
            Did::Answered
        }];
        self.returned(open.call.id, outcome, out);
    }
}

impl Engine {
    /// The agent profiles the project declares (#531).
    pub(crate) fn told_profiles(&mut self, list: Vec<crate::profile::Profile>) {
        self.profiles = list.into_iter().map(|p| (p.id.clone(), p)).collect();
    }

    /// Apply the host's journaled configuration ([`Event::Configure`]).
    pub(crate) fn configure(&mut self, setup: crate::event::Setup) {
        self.ask_wait_ms = setup.standings.ask_wait_s.map(|s| s.saturating_mul(1000));
        self.standings = setup.standings;
        self.sat();
        self.own_trees = setup.own_trees;
        self.former_addresses = setup.former_addresses;
        self.limits.root_fuel = setup.requests.unwrap_or(self.limits.given_fuel);
        self.limits.compact = setup.compact.unwrap_or(self.limits.given_compact);
        self.no_operator = setup.no_operator;
    }

    /// A way out the host raised, or what it did with the operator's
    /// choice, shown as a notice (#456).
    pub(crate) fn hosted(&mut self, event: Event, out: &mut Vec<Command>) {
        match event {
            Event::WayOut { question } => self.way_out(question, out),
            Event::Uncertain(Count::Filed {
                call,
                what,
                receipt,
            }) => self.told_filed(call, &what, &receipt),
            Event::Uncertain(count) => counted(count, out),
            Event::ToolOutput { call, chunk } => {
                out.push(Command::Show(View::CallOutput { call, chunk }));
            }
            Event::Loaded { skill, text } => self.operator_loaded(skill, text, out),
            Event::Work(ask) => self.work_asked(ask, out),
            Event::Settled { text } => out.push(Command::Show(View::Notice {
                agent: crate::id::AgentId::MAIN,
                text,
            })),
            Event::Tick { .. }
            | Event::TickBeside { .. }
            | Event::Prompt { .. }
            | Event::Attach(..)
            | Event::Verdict { .. }
            | Event::ModelText { .. }
            | Event::ModelItems { .. }
            | Event::ItemsDropped { .. }
            | Event::ModelCall { .. }
            | Event::ModelCalls { .. }
            | Event::ModelUsage { .. }
            | Event::ModelFailed { .. }
            | Event::ModelDone { .. }
            | Event::ToolReturned { .. }
            | Event::Interrupt { .. }
            | Event::OperatorMail { .. }
            | Event::TakeBack
            | Event::SessionEnd { .. }
            | Event::Rewind { .. }
            | Event::Rewound { .. }
            | Event::Cut { .. }
            | Event::Sealed { .. }
            | Event::OperatorAnswer { .. }
            | Event::OperatorChose { .. }
            | Event::Revoke { .. }
            | Event::SessionStart
            | Event::Profiles(_)
            | Event::Children(_)
            | Event::Instructions(_)
            | Event::Configure(_)
            | Event::Compact { .. }
            | Event::Weighed { .. }
            | Event::Digested { .. }
            | Event::Mode(_)
            | Event::AllowOpen { .. }
            | Event::ListApprovals
            | Event::ShowModes
            | Event::AuthChanged { .. }
            | Event::Model(_)
            | Event::Counted { .. }
            | Event::Starting { .. }
            | Event::Goal { .. }
            | Event::Task(_)
            | Event::Resumed => {}
            Event::OwedRenewed { agent, met } => self.renew_passed_owed(agent, &met, out),
        }
    }

    /// Raise a way out (#456): a request no call waits on. With no operator
    /// there is no box, and the refusal that raised it says what to do. One
    /// at a time: a second while one is open is the same question. A grant
    /// (#956) is the same question only when its words are.
    pub(crate) fn way_out(&mut self, question: Question, out: &mut Vec<Command>) {
        if self.no_operator
            || question.flaw().is_some()
            || (self.asks.iter())
                .filter(|open| open.detached)
                .filter_map(|open| open.question.as_ref())
                .any(|open| open.grant == question.grant && (!open.grant || *open == question))
        {
            return;
        }
        self.next_request = self.next_request.saturating_add(1);
        let request = RequestId(self.next_request);
        let at = asked::raise_at(self.asks.len()).min(self.asks.len());
        let call = Call {
            id: crate::id::CallId(0),
            agent: crate::id::AgentId::MAIN,
            tool: if question.grant { "roots" } else { "attempts" }.to_owned(),
            kind: crate::tool::Kind::Ask,
            subject: question.text.clone(),
            args: question.encode(),
            net: false,
            shows: Vec::new(),
            commit: None,
        };
        self.asks.insert(
            at,
            Open {
                request,
                agent: crate::id::AgentId::MAIN,
                call: call.clone(),
                consult: Consult(0),
                deadline: None,
                question: Some(question.clone()),
                detached: true,
                network: false,
            },
        );
        out.push(Command::Show(View::Asked {
            request,
            agent: call.agent,
            call: call.id,
            place: at,
            tool: call.tool,
            subject: call.subject,
            argv: None,
            question: Some(question),
            detail: Box::default(),
        }));
    }
    /// The standing of each effect, from the host's defaults and files.
    pub fn with_standings(mut self, standings: Standings) -> Self {
        self.ask_wait_ms = standings.ask_wait_s.map(|s| s.saturating_mul(1000));
        self.standings = standings;
        self
    }

    /// An unread call is already refused (#1836). Answer its batch slot
    /// locally: even asking a site can load a skill or record a rule hit.
    pub(super) fn judge_call(
        &mut self,
        agent: AgentId,
        pos: usize,
        id: CallId,
        wait: Consult,
        out: &mut Vec<Command>,
    ) {
        let Some(held) = self.agents.get(&agent).and_then(|s| s.calls.get(pos)) else {
            return;
        };
        let site = super::effect::gate(held);
        if !held.unread {
            return self.consult(agent, Some(pos), site, wait, out);
        }
        let why = match &held.wants {
            Some(Err(why)) => why.as_str(),
            _ => "the call's arguments did not read",
        };
        let (reason, next) = why.split_once("; next: ").unwrap_or((why, ""));
        let verdict = Verdict::deny(reason, next);
        let input = crate::turn::Input::Judged(wait, verdict.decision.word());
        self.explain(agent, site, Refused::Call(id, pos), verdict, out);
        self.call_step(agent, pos, input, out);
    }

    /// The call at `pos` of `agent`'s batch, judged at pre-tool (#550).
    pub(crate) fn needed_at(
        &self,
        agent: crate::id::AgentId,
        pos: usize,
        phase: Phase,
        verdict: &Verdict,
    ) -> Option<Verdict> {
        match (phase, self.agents.get(&agent)) {
            (Phase::Judging(..), Some(state)) => state
                .calls
                .get(pos)
                .and_then(|held| self.needed(&held.call, verdict)),
            _ => None,
        }
    }

    /// What the call's standing makes of a site's verdict at pre-tool:
    /// `None` when it changes nothing.
    pub(crate) fn needed(&self, call: &Call, verdict: &Verdict) -> Option<Verdict> {
        if call.kind == crate::tool::Kind::Commit
            && let Some(fault) = self.commit_needed(call, verdict)
        {
            return Some(fault);
        }
        if call.kind == crate::tool::Kind::Push
            && let Some(fault) = super::approvals::commits::push_needed(self, call, verdict)
        {
            return Some(fault);
        }
        if call.kind == crate::tool::Kind::Forward
            && let Some(fault) = super::approvals::commits::forward_needed(self, call, verdict)
        {
            return Some(fault);
        }
        if call.tool == "merge"
            && call.kind == crate::tool::Kind::Write
            && let Some(barred) = call.commit.as_deref().and_then(|p| p.barred.as_deref())
        {
            return Some(refused(verdict, barred, "run compose again"));
        }
        if call.kind == crate::tool::Kind::Worktree {
            return self.worktree_needed(call, verdict);
        }
        // With the free run (or in `open` when not kept contained) the command
        // has no sandbox and may write `.git`; let `judged` report `Off` rules.
        let contained = call.kind == crate::tool::Kind::Shell
            && !self.allowed_for(call, false).free()
            && (self.mode() != writfold_core::native::approval::Mode::Open
                || self.mode_shown().open_kept);
        if contained
            && let Some((why, next)) = crate::standings::contained_git_refusal(&call.subject)
        {
            return Some(Verdict::deny(why, next));
        }
        let wants = match self.wants(call) {
            Ok(wants) => wants,
            Err(why) => {
                let (why, next) = why
                    .split_once("; next: ")
                    .unwrap_or((&why, "do it another way"));
                return Some(refused(verdict, why.trim_start_matches("error: "), next));
            }
        };
        // Why a command may not run with no sandbox, in its own words, when
        // it asked for none.
        let uncontained = crate::standings::reaches_in(&wants.must).contains(&Reach::Outside);
        if uncontained && let Some(prefix) = self.standings.forbidden_outside(&call.subject) {
            return Some(refused(
                verdict,
                &format!("the project says `{prefix}` never runs outside the sandbox"),
                crate::rung::next(&call.args)
                    .as_deref()
                    .unwrap_or("run it contained, or do without it"),
            ));
        }
        if uncontained && let Some(Kept::Lacks(what)) = self.kept_in(call) {
            return Some(refused(
                verdict,
                &format!(
                    "this agent was not given {what}, so it has no command outside the sandbox"
                ),
                "run it contained, or do without it",
            ));
        }
        if call.kind == crate::tool::Kind::Web
            && let Some(refusal) = self.web_refusal(call)
        {
            return Some(refusal);
        }
        self.judged(call, &wants, verdict)
    }
}

/// The count of uncertain calls was carried or ended (#972).
fn counted(count: Count, out: &mut Vec<Command>) {
    let dismissed = count == Count::Dismissed;
    out.push(Command::Show(View::Uncertain(count)));
    if dismissed {
        out.push(Command::Show(View::Notice {
            agent: crate::id::AgentId::MAIN,
            text: "the count of uncertain calls is cleared".to_owned(),
        }));
    }
}
