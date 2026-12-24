//! Auto and confirm (#550) share this file: what a call needs of the
//! operator before it runs. Auto asks only what the standings say and
//! `outside` always; confirm also asks before a change. The kernels are
//! Core's: `approval::standing` and `approval::need`, proved; a rule's deny
//! stays a deny and with no operator a question is a refusal.
//! The `ask` tool in the engine (#549). A call of kind `ask` is judged at
//! pre-tool like any other; dispatching it raises a request to the
//! operator on the same queue as a permission (#546). The operator is the
//! tool's worker: the call stays running while the box is open, and the
//! answer is its result, recorded at post-tool and released like any.
use super::{Engine, ask::Open};
use crate::did::Did;
use crate::event::Count;
use crate::standings::{Reach, Standings};
use crate::turn::Phase;
use crate::wants::{Act, Want, Wants};
use crate::{
    event::{Closure, Command, View},
    id::{Consult, RequestId},
    question::{Choice, Question},
    tool::{Call, Coverage, Kept, Kind, Status},
};
use crate::{
    event::{Event, Mode},
    site::Verdict,
};
use writfold_core::native::asked;
use writfold_core::{
    guard::Decision,
    native::{approval::Standing, authority::By},
};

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
        if !self.may_ask(call.agent, super::effect::of(call)) {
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
        self.no_operator = setup.no_operator;
    }

    /// A way out the host raised, or what it did with the operator's
    /// choice, shown as a notice (#456).
    pub(crate) fn hosted(&mut self, event: Event, out: &mut Vec<Command>) {
        match event {
            Event::WayOut { question } => self.way_out(question, out),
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
            | Event::AuthChanged { .. }
            | Event::Model(_)
            | Event::Counted { .. }
            | Event::Resumed => {}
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
        // In open the command runs with no sandbox and may write `.git`.
        if call.kind == crate::tool::Kind::Shell
            && self.mode() != Mode::Open
            && crate::standings::commits_by_hand(&call.subject)
        {
            return Some(Verdict::deny(
                "a contained command cannot write `.git`: a commit is made by the `commit` tool",
                "use the commit tool",
            ));
        }
        if call.kind == crate::tool::Kind::Worktree {
            return self.worktree_needed(call, verdict);
        }
        if call.kind == crate::tool::Kind::Shell
            && self.mode() != Mode::Open
            && crate::standings::adds_a_worktree(&call.subject)
        {
            return Some(Verdict::deny(
                "a contained command cannot write `.git`: a worktree is made by the `worktree` tool",
                "use the worktree tool",
            ));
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

    /// A web call to an origin the lists do not allow, or to a URL with no
    /// origin, is denied without asking: asking cannot widen an allowlist.
    fn web_refusal(&self, call: &Call) -> Option<Verdict> {
        let Some(origin) = crate::web::origin_of(&call.subject) else {
            return Some(Verdict::deny(
                "the web tool takes one absolute http or https URL with no credentials",
                "name the page as https://host/path",
            ));
        };
        if self.standings.web_allowed(&origin) {
            return None;
        }
        let why = if self.standings.web_operator.is_empty() {
            "the operator's harness file lists no web origin, so there is no web".to_owned()
        } else {
            format!(
                "{origin} is not in the web allowlist (the operator's list met with the project's)"
            )
        };
        Some(Verdict::deny(
            &why,
            "do without it; only the operator's own file can list an origin",
        ))
    }

    /// The files that turn off the first of `reaches` that is off.
    fn turned_off_by(&self, reaches: &[Reach]) -> String {
        (reaches.iter())
            .find_map(|reach| self.standings.turned_off_by(*reach))
            .unwrap_or_else(|| "a harness file".to_owned())
    }

    /// What `permit` makes of the call: held, asked or refused, in the
    /// operator's words. `None` when the site's verdict stands.
    fn judged(&self, call: &Call, wants: &Wants, verdict: &Verdict) -> Option<Verdict> {
        // A rule's refusal keeps its own words.
        if verdict.decision == Decision::Deny {
            return None;
        }
        let (musts, permitted) = self.permitted(call, wants);
        if permitted.word == verdict.decision {
            return None;
        }
        // In open a rule's `ask` is held: the verdict it came with passes.
        let named = |places: &[usize]| -> Vec<Want> {
            (places.iter())
                .filter_map(|at| musts.get(*at).cloned())
                .collect()
        };
        let words = |of: &[Want]| {
            let reaches = crate::standings::reaches_in(of);
            let named: Vec<&str> = reaches.iter().map(|reach| reach.words()).collect();
            named.join(" and ")
        };
        let (reason, fix) = match permitted.refused {
            _ if permitted.word == Decision::Pass => (String::new(), ""),
            None => (
                format!(
                    "{} needs the operator's approval",
                    words(&named(&permitted.asks))
                ),
                "",
            ),
            Some(refused) => {
                let want = musts.get(refused.at)?;
                self.refusal(call, want, refused.by, &words(std::slice::from_ref(want)))
            }
        };
        let mut shown = Verdict::deny(&reason, fix);
        shown.decision = permitted.word;
        shown.injected = verdict.injected.clone();
        if fix.is_empty() {
            shown.fix = None;
        }
        if permitted.word == Decision::Pass {
            shown.reason = String::new();
        }
        Some(shown)
    }

    /// Why `want` is refused, by who refused it, and the next step.
    fn refusal(&self, call: &Call, want: &Want, by: By, words: &str) -> (String, &'static str) {
        let reach = crate::standings::reach_of(want);
        match by {
            By::Reserved => (
                format!(
                    "{} is in a reserved place (.git, .writfold/), which no tool writes",
                    call.subject
                ),
                "name another path",
            ),
            By::NoOperator => (
                format!("{words} needs the operator's approval and there is no operator"),
                "none without an operator",
            ),
            By::Parent => {
                let what = (self.lacks(call.agent).into_iter())
                    .find(|(act, _)| *act == want.act)
                    .map_or(words, |(_, what)| what.trim_start_matches("the "));
                (format!("this agent holds no {what} grant"), "do without it")
            }
            By::Rule(_) | By::OwnFile | By::Project | By::Mode(_) | By::Answer(_) | By::Nobody => {
                // A command outside the sandbox is also refused by a `no` on
                // what it could do there: say which, since nobody turned
                // `outside` off.
                let barred = (reach == Some(Reach::Outside)
                    && self.standings.declared(Reach::Outside) != Standing::Off)
                    .then(|| self.off_elsewhere())
                    .flatten();
                if let Some(other) = barred {
                    return (
                        format!(
                            "running outside the sandbox is refused: {} turns off {}",
                            self.turned_off_by(&[other]),
                            other.words()
                        ),
                        "run it contained, or do without it",
                    );
                }
                // Changing the work tree turned off bars a write beyond it too.
                let change = (want.act == Act::Write).then_some(Reach::Change);
                let off: Vec<Reach> = reach.into_iter().chain(change).collect();
                let words = (off.iter())
                    .find(|reach| self.standings.turned_off_by(**reach).is_some())
                    .map_or(words, |reach| reach.words());
                (
                    format!("{} turns off {words}", self.turned_off_by(&off)),
                    "do without it; only that file can turn it on",
                )
            }
        }
    }
}

/// The site's verdict, refused with `reason`.
fn refused(of: &Verdict, reason: &str, fix: &str) -> Verdict {
    let mut verdict = Verdict::deny(reason, fix);
    verdict.injected = of.injected.clone();
    verdict
}

/// The count of uncertain calls was carried or ended (#972).
fn counted(count: Count, out: &mut Vec<Command>) {
    out.push(Command::Show(View::Uncertain(count)));
    if count == Count::Dismissed {
        out.push(Command::Show(View::Notice {
            agent: crate::id::AgentId::MAIN,
            text: "the count of uncertain calls is cleared".to_owned(),
        }));
    }
}
