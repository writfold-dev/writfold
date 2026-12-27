//! What a stopped turn leaves its agent to know (#1064): every call of the
//! step it was in gets its row, in the order written, and the next request
//! says which children the step had. A report that was recorded is the
//! spawn's result, as if the turn had gone on; a child stopped with the
//! turn is named, with where to read what it did.
//!
//! A child that had ended before the stop keeps its report (#1821). One the
//! `subagent-return` site had not judged is given marked, as nothing the
//! parent may count: it is judged if the site answers before the next request.
use super::calls::running;
use super::report::{How, REPORT_LIMIT, Release};
use super::{Command, Engine, Released, Tree, View};
use crate::turn::Ended as TurnEnded;
use crate::turn::Phase;
use crate::{
    id::{AgentId, CallId, Consult},
    site::{Site, Verdict},
    tool::{Kind, Outcome, Status},
};
use writfold_core::guard::Decision;
use writfold_core::native::batch::Slot;

/// What is said of a report no site judged before the stop.
pub const UNCHECKED: &str =
    "this report was not checked before the stop and counts for nothing yet";

/// A report given without its verdict, kept on the child that made it.
#[derive(Debug)]
pub(crate) struct Unchecked {
    /// The wait of the site that was asked and has not answered, with the
    /// result as it is if it passes.
    asked: Option<(Consult, Outcome)>,
    /// The site's words, if it refused it after the stop.
    refused: Option<String>,
}

/// One child of the stopped step.
struct Left {
    call: CallId,
    agent: AgentId,
    address: String,
    /// The calls it had made, the running ones among them.
    calls: u64,
    own_tree: bool,
    /// Last words still waiting on the stop site, not an ended report.
    stopped_words: Option<String>,
    /// Its report, when it had ended before the stop.
    ended: Option<Ended>,
}

/// The report of a child that had ended.
struct Ended {
    status: Status,
    words: String,
    asked: Option<(Consult, Outcome)>,
    /// The refusal of a site that had already denied it: why, and the fix.
    denied: Option<(String, Option<String>)>,
}

impl Engine {
    /// `agent`'s step is being cut short: say what each of its open calls
    /// came to. Called while the batch still holds them. The calls it gave
    /// a result here.
    pub(super) fn leave(
        &mut self,
        agent: AgentId,
        how: TurnEnded,
        out: &mut Vec<Command>,
    ) -> Vec<CallId> {
        let mut given = Vec::new();
        let left = self.children_of_step(agent);
        let Some(state) = self.agents.get(&agent) else {
            return given;
        };
        // Every call not yet released gets its row, so none is left to
        // the adapter to close.
        let open: Vec<(usize, CallId, Kind)> = (state.batch.released..state.batch.size)
            .filter_map(|at| {
                let held = state.calls.get(at)?;
                Some((at, held.call.id, held.call.kind))
            })
            .collect();
        let slots = state.batch.slots;
        let answered = |at: usize| matches!(slots.get(at), Some(Slot::Answered(_)));
        for (at, call, kind) in open {
            if answered(at) {
                self.release(agent, call, out);
                continue;
            }
            let row = match left.iter().find(|child| child.call == call) {
                Some(child) if kind == Kind::Spawn && child.ended.is_some() => {
                    given.push(call);
                    self.give_ended(agent, (child, how), out);
                    continue;
                }
                Some(child) if kind == Kind::Spawn => Released::Result {
                    call,
                    outcome: super::agents::report(Status::Error, child.stopped(how)),
                },
                _ => Released::Interrupted { call },
            };
            if let Some(state) = self.agents.get_mut(&agent) {
                state.released.push(row);
            }
        }
        self.note_children(agent, how, &left);
        given
    }

    /// The result of the call at `pos` is withheld, which ends the turn:
    /// what the site said of it is kept for the row the cut gives it.
    pub(super) fn withheld(&mut self, agent: AgentId, pos: usize, verdict: &Verdict) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        let settling = matches!(
            state.batch.slots.get(pos),
            Some(Slot::Live(Phase::Settling(..)))
        );
        let kept = settling && verdict.decision != Decision::Pass;
        if let Some(held) = state.calls.get_mut(pos).filter(|_| kept) {
            held.refusal = Some((verdict.reason.clone(), verdict.fix.clone()));
        }
    }

    /// The result of a spawn whose child had ended: its report, marked,
    /// or the refusal a site had already given it.
    fn give_ended(
        &mut self,
        agent: AgentId,
        (child, how): (&Left, TurnEnded),
        out: &mut Vec<Command>,
    ) {
        let Some(ended) = &child.ended else {
            return;
        };
        let call = child.call;
        let (row, released, trailer) = match ended.denied.clone() {
            Some((reason, fix)) => (
                Released::Refusal { call, reason, fix },
                How::Refused,
                "refused",
            ),
            None => (
                Released::Result {
                    call,
                    outcome: super::agents::report(
                        Status::Error,
                        child.unchecked(how, &ended.words),
                    ),
                },
                How::Result(Status::Error),
                "not checked",
            ),
        };
        if let Some(state) = self.agents.get_mut(&child.agent) {
            state.unchecked = Some(Box::new(Unchecked {
                asked: ended.asked.clone(),
                refused: ended.denied.as_ref().map(|(reason, _)| reason.clone()),
            }));
        }
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        match released {
            How::Result(status) => state.tally.result(Kind::Spawn, status),
            How::Refused | How::Stopped | How::Cut => state.tally.refuse(),
        }
        state.released.push(row);
        out.push(Command::Release(Release {
            agent,
            call,
            kind: Kind::Spawn,
            how: released,
        }));
        out.push(Command::Show(View::CallFinished {
            call,
            status: Status::Error,
            trailer: trailer.to_owned(),
            did: Vec::new(),
        }));
    }

    /// `subagent-return` answered after the stop had cut its call: the row
    /// not yet sent becomes the report as it is, or the refusal.
    pub(super) fn late_report(
        &mut self,
        parent: AgentId,
        site: Site,
        consult: Consult,
        call: Option<CallId>,
        verdict: &Verdict,
        out: &mut Vec<Command>,
    ) -> bool {
        let (Site::SubagentReturn, Some(call)) = (site, call) else {
            return false;
        };
        // A request held for mail has already taken the parent's rows.
        // Once sent, neither the row nor the child's transcript may change.
        let Some(at) = self.agents.get_mut(&parent).and_then(|state| {
            state
                .unsent()
                .iter()
                .position(|row| matches!(row, Released::Result { call: of, .. } if *of == call))
        }) else {
            return false;
        };
        let Some(child) = self
            .agents
            .values_mut()
            .find(|state| state.parent == Some((parent, call)))
        else {
            return false;
        };
        let Some(held) = child.unchecked.as_mut() else {
            return false;
        };
        let Some((_, mut outcome)) = held.asked.take_if(|(wait, _)| *wait == consult) else {
            return false;
        };
        let row = if verdict.decision == Decision::Pass {
            child.unchecked = None;
            outcome.receipt.record = verdict.record.clone();
            Released::Result { call, outcome }
        } else {
            held.refused = Some(verdict.reason.clone());
            Released::Refusal {
                call,
                reason: verdict.reason.clone(),
                fix: verdict.fix.clone(),
            }
        };
        let Some(parent_state) = self.agents.get_mut(&parent) else {
            return false;
        };
        let rows = parent_state.unsent();
        if let Some(sent) = rows.get_mut(at) {
            *sent = row;
        }
        Self::inject_into(parent, rows, verdict, out);
        true
    }

    /// What `agent`'s own transcript says of a report it gave that no site
    /// had judged when its parent was stopped.
    #[must_use]
    pub fn report_note(&self, agent: AgentId) -> Option<String> {
        let held = self.agents.get(&agent)?.unchecked.as_ref()?;
        Some(match &held.refused {
            Some(reason) => format!("this report was refused at subagent-return: {reason}"),
            None => UNCHECKED.to_owned(),
        })
    }

    /// The report of a child that had ended before its parent was stopped:
    /// while its tree is sealed, while its counts are read, or while
    /// `subagent-return` judges it.
    fn ended_report(&self, agent: AgentId, id: AgentId, call: CallId) -> Option<Ended> {
        let unjudged = |how, words: String| Ended {
            status: super::agents::child_status(how),
            words,
            asked: None,
            denied: None,
        };
        let child = self.agents.get(&id)?;
        if let Some(how) = child.sealing {
            let said = if child.tail.is_empty() {
                &child.said_before
            } else {
                &child.tail
            };
            return Some(unjudged(how, said.clone()));
        }
        if let Some(waiting) = self.counting.get(&id) {
            return Some(unjudged(waiting.how, waiting.message.clone()));
        }
        let state = self.agents.get(&agent)?;
        let at = state.calls.iter().position(|held| held.call.id == call)?;
        let held = state.calls.get(at)?;
        let status = held.child_status?;
        let outcome = held.outcome.clone()?;
        let Some(Slot::Live(Phase::Settling(_, wait))) = state.batch.slots.get(at) else {
            return None;
        };
        // A refusal that is already there ends the turn: the report is not
        // waiting for anything.
        let denied = held.refusal.clone();
        Some(Ended {
            status,
            words: outcome.text.clone(),
            asked: denied.is_none().then_some((*wait, outcome)),
            denied,
        })
    }

    /// The children the calls of `agent`'s step started, in call order.
    fn children_of_step(&self, agent: AgentId) -> Vec<Left> {
        let Some(state) = self.agents.get(&agent) else {
            return Vec::new();
        };
        let mine = |call: CallId| state.calls.iter().any(|held| held.call.id == call);
        let mut left: Vec<Left> = (self.agents.iter())
            .filter_map(|(id, child)| {
                let (parent, call) = child.parent?;
                if parent != agent || !mine(call) {
                    return None;
                }
                let busy = running(child.batch, &child.calls).len();
                let stopped_words = if matches!(child.turn.phase, Phase::Stopping(_)) {
                    let end = child.tail.floor_char_boundary(REPORT_LIMIT);
                    child
                        .tail
                        .get(..end)
                        .filter(|s| !s.trim().is_empty())
                        .map(str::to_owned)
                } else {
                    None
                };
                Some(Left {
                    call,
                    agent: *id,
                    address: child.address.clone(),
                    calls: (child.tally.calls)
                        .saturating_add(u64::try_from(busy).unwrap_or(u64::MAX)),
                    own_tree: matches!(child.tree, Tree::Own(_)),
                    stopped_words,
                    ended: self.ended_report(agent, *id, call),
                })
            })
            .collect();
        left.sort_by_key(|child| child.call);
        left
    }

    /// One note for all of them, after their calls' rows.
    fn note_children(&mut self, agent: AgentId, how: TurnEnded, left: &[Left]) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        if left.is_empty() {
            return;
        }
        let each: Vec<String> = left
            .iter()
            .map(|child| {
                let status = (state.calls.iter())
                    .find(|held| held.call.id == child.call)
                    .and_then(|held| held.child_status)
                    .or_else(|| child.ended.as_ref().map(|ended| ended.status));
                let ended = match status {
                    Some(Status::Ok) => "reported".to_owned(),
                    Some(Status::Error | Status::Lost) => "failed".to_owned(),
                    None => format!("stopped after {} calls", child.calls),
                };
                let (name, number) = (&child.address, child.agent.0);
                format!("{name} (agent {number}) {ended}, read agent:{number}")
            })
            .collect();
        state.released.push(Released::Note {
            source: "stopped".to_owned(),
            text: format!(
                "the last turn {}; its children: {}",
                ending(how),
                each.join("; ")
            ),
        });
    }
}

impl super::Agent {
    fn unsent(&mut self) -> &mut Vec<Released> {
        self.hold
            .as_mut()
            .map_or(&mut self.released, |hold| &mut hold.released)
    }
}

/// What happened to the turn, as its rows say it.
fn ending(how: TurnEnded) -> &'static str {
    if how == TurnEnded::Interrupted {
        "was stopped"
    } else {
        "ended"
    }
}

impl Left {
    /// The result of its spawn call when it had ended and nothing judged it.
    fn unchecked(&self, how: TurnEnded, words: &str) -> String {
        let (name, number) = (&self.address, self.agent.0);
        let mut text = format!(
            "{UNCHECKED}. {name} (agent {number}) had ended before the turn {}; read agent:{number}.",
            ending(how)
        );
        if self.own_tree {
            text.push_str(&format!(" Its tree is kept: adopt {name}, or spawn again."));
        }
        let shown: String = words.chars().take(REPORT_LIMIT).collect();
        if shown.trim().is_empty() {
            text.push_str("\nIt wrote no final words.");
        } else {
            text.push_str(&format!("\n\nIts report:\n{shown}"));
        }
        text
    }

    /// The result of its spawn call: it was stopped with the turn.
    fn stopped(&self, how: TurnEnded) -> String {
        let (name, number) = (&self.address, self.agent.0);
        let end = if self.stopped_words.is_some() {
            "its stop had not been judged"
        } else {
            "it was stopped with the turn and made no report"
        };
        let mut text = format!(
            "stopped: the turn {} while {name} (agent {number}) worked; {end}. It had made {} {}. What it did: read agent:{number}.",
            if how == TurnEnded::Interrupted {
                "was interrupted"
            } else {
                "ended"
            },
            self.calls,
            if self.calls == 1 { "call" } else { "calls" }
        );
        if self.own_tree {
            text.push_str(&format!(" Its tree is kept: adopt {name}, or spawn again."));
        }
        if let Some(words) = &self.stopped_words {
            text.push_str(&format!(
                "\n\nIts unsettled words (not a report; they count for nothing):\n{words}"
            ));
        }
        text
    }
}
