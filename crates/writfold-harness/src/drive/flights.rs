//! The requests that are out (#1837). One queue serves them in the order
//! they were asked, at most [`OUT`] at a time, and what comes back arrives
//! on one channel with the rows and the end of a running call, so the
//! session's thread waits with no timer (#1829). Nothing is journaled here:
//! an arrival becomes events only when the session's thread lands it, and
//! the order it applies them in is the journal's (`spec/AgentLoop.tla`).
use super::{Driver, Ports, replies::held};
use crate::{
    engine::Engine,
    event::{Event, Released, View},
    id::AgentId,
    port::{Flight, Landed, Model, ModelStep},
    turn::Phase,
};
use std::{
    collections::VecDeque,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, mpsc},
};
use tauten::pool::{Handle, Pool};
use tauten::stamped::{Rev, Stamped, StateCell};

/// How many requests may be out at once.
pub(super) const OUT: usize = 8;

/// What wakes the edge's wait for what was put in the channel.
pub(super) type Wake = Arc<dyn Fn() + Send + Sync>;

/// What a thread of the driver's sends back.
pub(super) enum Came {
    Landed(Handle<Out>, Landed),
    /// A row of a running call.
    Row(Event),
    /// A background tool call finished (#919).
    ToolDone {
        call: crate::id::CallId,
        outcome: crate::tool::Outcome,
        class: crate::tool::ResultClass,
    },
    /// The running work has ended.
    Over,
}

/// Where a thread puts what it has: the channel first, then the wake.
#[derive(Clone)]
pub(super) struct Post {
    to: mpsc::Sender<Came>,
    wake: Option<Wake>,
}

impl Post {
    pub(super) fn send(&self, came: Came) {
        // The other end lives as long as the driver.
        self.to.send(came).ok();
        if let Some(wake) = &self.wake {
            wake();
        }
    }
}

struct Waiting {
    agent: AgentId,
    released: Vec<Released>,
    /// The bytes assembled for it, once they were; none inside for a model
    /// with no wire.
    bytes: Option<Option<String>>,
    /// The site refused it beside a running call: it is judged again after.
    refused: bool,
}

/// Revision-tracked state of one in-flight model request (`tauten::stamped`).
/// Withdrawing the turn mutates the cell and advances `revision`, invalidating
/// the [`Stamped<AgentId>`] captured when the flight left so a late arrival
/// cannot commit to a finished turn.
#[derive(tauten::Marked)]
struct FlightState {
    revision: Rev,
    withdrawn: bool,
}

pub(super) struct Out {
    agent: AgentId,
    state: StateCell<FlightState>,
    /// Captured before the request left the session thread; committed only if
    /// `state` has not been mutated (withdrawn) in the meantime.
    stamp: Stamped<AgentId>,
}

pub(super) struct Flights {
    waiting: VecDeque<Waiting>,
    /// Generational arena backed by Lean-proved `tauten-pool-kernel` (A06).
    out: Pool<Out>,
    active: Vec<Handle<Out>>,
    arrived: VecDeque<(Handle<Out>, Landed)>,
    /// Finished flights no longer take a slot, but their turns can still
    /// be withdrawn until the running call ends and the answers land.
    deferred: VecDeque<(AgentId, Landed)>,
    told_full: bool,
    to: mpsc::Sender<Came>,
    from: mpsc::Receiver<Came>,
    /// Taken off the channel by a wait, not yet looked at.
    taken: VecDeque<Came>,
    /// Streaming output rows received from background tool workers (#919).
    tool_rows: VecDeque<Event>,
    /// Completed background tool calls received in return order (#919).
    tool_done: VecDeque<(
        crate::id::CallId,
        crate::tool::Outcome,
        crate::tool::ResultClass,
    )>,
}

impl Default for Flights {
    fn default() -> Self {
        let (to, from) = mpsc::channel();
        Flights {
            waiting: VecDeque::new(),
            out: Pool::new(),
            active: Vec::new(),
            arrived: VecDeque::new(),
            deferred: VecDeque::new(),
            told_full: false,
            to,
            from,
            taken: VecDeque::new(),
            tool_rows: VecDeque::new(),
            tool_done: VecDeque::new(),
        }
    }
}

impl std::fmt::Debug for Flights {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("Flights")
            .field("waiting", &self.waiting.len())
            .field("out", &self.out.len())
            .finish_non_exhaustive()
    }
}

impl Flights {
    pub(super) fn ask(&mut self, agent: AgentId, released: Vec<Released>) {
        self.waiting.push_back(Waiting {
            agent,
            released,
            bytes: None,
            refused: false,
        });
    }

    pub(super) fn post(&self, wake: Option<Wake>) -> Post {
        Post {
            to: self.to.clone(),
            wake,
        }
    }

    pub(super) fn tool_post(&self, wake: Option<Wake>) -> crate::port::ToolPost {
        let row_post = self.post(wake.clone());
        let done_post = self.post(wake);
        crate::port::ToolPost::new(
            Arc::new(move |call, chunk| {
                row_post.send(Came::Row(Event::ToolOutput { call, chunk }));
            }),
            Arc::new(move |call, outcome, class| {
                done_post.send(Came::ToolDone {
                    call,
                    outcome,
                    class,
                });
            }),
        )
    }

    /// Take what has come: arrivals are kept, rows go to `rows`, tool
    /// completions are queued in return order. Whether scoped work said it is over.
    pub(super) fn drain(&mut self, rows: &mut Vec<Event>) -> bool {
        let mut over = false;
        self.taken.extend(self.from.try_iter());
        for came in self.taken.drain(..) {
            match came {
                Came::Landed(ticket, landed) => self.arrived.push_back((ticket, landed)),
                Came::Row(event) => rows.push(event),
                Came::ToolDone {
                    call,
                    outcome,
                    class,
                } => self.tool_done.push_back((call, outcome, class)),
                Came::Over => over = true,
            }
        }
        over
    }

    /// Drain channel into internal buffers without discarding tool rows (#919).
    pub(super) fn drain_tools(&mut self) {
        let mut rows = Vec::new();
        let _ = self.drain(&mut rows);
        self.tool_rows.extend(rows);
    }

    pub(super) fn take_tool_rows(&mut self) -> Vec<Event> {
        self.tool_rows.drain(..).collect()
    }

    pub(super) fn take_tool_done(
        &mut self,
    ) -> Option<(
        crate::id::CallId,
        crate::tool::Outcome,
        crate::tool::ResultClass,
    )> {
        self.tool_done.pop_front()
    }

    /// Wait for one more thing, with no edge to wait on.
    pub(super) fn wait(&mut self) {
        // A sender is held here, so this ends only with a thing.
        self.taken.extend(self.from.recv().ok());
    }

    /// Whether any request is out or has arrived and was not landed.
    pub(super) fn busy(&self) -> bool {
        !self.out.is_empty() || !self.deferred.is_empty()
    }

    pub(super) fn has_arrivals(&self) -> bool {
        !self.arrived.is_empty()
            || !self.deferred.is_empty()
            || !self.tool_rows.is_empty()
            || !self.tool_done.is_empty()
    }

    pub(super) fn none_waits(&self) -> bool {
        self.waiting.is_empty()
    }

    pub(super) fn defer(&mut self, agent: AgentId, answer: Landed) {
        self.deferred.push_back((agent, answer));
    }

    /// On return from the call, deferred answers precede newer arrivals.
    pub(super) fn ready(&mut self, beside: bool) -> Option<(AgentId, Landed)> {
        if !beside && let Some(answer) = self.deferred.pop_front() {
            return Some(answer);
        }
        self.arrival()
    }

    /// The next answer of a turn that still waits for it.
    pub(super) fn arrival(&mut self) -> Option<(AgentId, Landed)> {
        while let Some((ticket, landed)) = self.arrived.pop_front() {
            if let Some(mut out) = self.out.remove(ticket) {
                self.active.retain(|h| *h != ticket);
                if let Ok(agent) = out.state.commit(out.stamp, |_, agent| agent) {
                    return Some((agent, landed));
                }
            }
        }
        None
    }

    /// The requests of turns that no longer wait for an answer: one still
    /// waiting is put in its conversation and never sent; one out is
    /// withdrawn, the model is told, and it keeps its place until it ends.
    pub(super) fn withdraw(&mut self, engine: &Engine, model: &mut dyn Model) {
        let over = |agent| engine.phase(agent) != Some(Phase::Model);
        self.waiting.retain(|next| {
            if !over(next.agent) {
                return true;
            }
            if next.bytes.is_some() {
                model.forget(next.agent);
            } else {
                // Keep the journal's rows, without building a request the
                // provider will never see or advancing its request clock.
                model.recall(next.agent, crate::port::Past::Released(&next.released));
            }
            false
        });
        self.deferred.retain(|(agent, _)| {
            if !over(*agent) {
                return true;
            }
            model.withdraw(*agent);
            false
        });
        for handle in &self.active {
            if let Some(out) = self.out.get_mut(*handle)
                && !out.state.read().withdrawn
                && over(out.agent)
            {
                out.state.mutate(|s| s.withdrawn = true);
                model.withdraw(out.agent);
            }
        }
    }

    /// What is said once when every place is held by a withdrawn request
    /// and another waits.
    pub(super) fn full(&mut self) -> Option<View> {
        let stuck = self.out.len() >= OUT
            && !self.waiting.is_empty()
            && self
                .active
                .iter()
                .filter_map(|h| self.out.get(*h))
                .all(|out| out.state.read().withdrawn);
        let first = stuck && !self.told_full;
        self.told_full = stuck;
        first.then(|| View::Notice {
            agent: AgentId::MAIN,
            text: format!("{OUT} stopped requests have not ended; the next leaves when one does"),
        })
    }

    fn send(
        &mut self,
        (agent, flight): (AgentId, Flight),
        model: &mut dyn Model,
        wake: Option<Wake>,
    ) {
        let state = StateCell::new(FlightState {
            revision: Rev::INITIAL,
            withdrawn: false,
        });
        let stamp = state.stamp(|_| agent);
        let ticket = self.out.insert(Out {
            agent,
            state,
            stamp,
        });
        self.active.push(ticket);
        match flight {
            Flight::Here(steps) => {
                self.arrived.push_back((ticket, Landed::Steps(steps)));
            }
            Flight::Away(perform) => {
                let post = self.post(wake);
                model.perform(Box::new(move || {
                    let landed = catch_unwind(AssertUnwindSafe(perform)).unwrap_or_else(|_| {
                        let why = "the request failed".to_owned();
                        Landed::Steps(vec![ModelStep::Failed(why)])
                    });
                    post.send(Came::Landed(ticket, landed));
                }));
            }
        }
    }
}

impl Driver {
    /// Let the waiting requests leave, oldest first, while there is a place.
    /// Each is assembled, and the policy sees its exact bytes at the
    /// model-request site as it leaves (#454). Beside a running call a
    /// refusal is not applied: the request waits and is judged again, since
    /// the policy's files may be half written. Anything it did is a step.
    pub(super) fn launch(
        &mut self,
        ports: &mut Ports<'_>,
        (beside, wake): (bool, Option<Wake>),
    ) -> bool {
        let (mut did, mut at) = (false, 0);
        while self.flights.out.len() < OUT {
            let Some(mut next) = self.flights.waiting.remove(at) else {
                break;
            };
            if beside && next.refused {
                self.flights.waiting.insert(at, next);
                at = at.saturating_add(1);
                continue;
            }
            let bytes = (next.bytes.take())
                .unwrap_or_else(|| ports.model.assemble(next.agent, &next.released));
            let reason = bytes.as_ref().and_then(|b| held(next.agent, b, ports));
            match reason {
                Some(_) if beside => {
                    (next.bytes, next.refused) = (Some(bytes), true);
                    self.flights.waiting.insert(at, next);
                    at = at.saturating_add(1);
                }
                Some(reason) => {
                    ports.model.forget(next.agent);
                    let agent = next.agent;
                    self.push(Event::ModelFailed { agent, reason });
                    did = true;
                }
                None => {
                    let flight = ports.model.start(next.agent, &next.released);
                    let sent = (next.agent, flight);
                    self.flights.send(sent, ports.model, wake.clone());
                    did = true;
                }
            }
        }
        did
    }
}

#[cfg(test)]
mod tests;
