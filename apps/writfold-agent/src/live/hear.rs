//! Hearing the operator while a turn runs (#871, #872): between its steps,
//! and while a request or a call is out.
use super::{Clock, Msg};
use crate::{cancels::Cancels, wake::Post};
use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;
use writfold_harness::{
    drive::{Aside, Driver, Heard, Ports},
    engine::Engine,
    event::{Event, View, WorkAsk},
    id::{AgentId, RequestId},
    turn::Ended,
};

/// Whether an event counts in the middle of a turn. What may take something
/// away does ([`Event::goes_first`]). A reply names a request that can expire
/// during the turn, so it too passes what waits for the turn to end.
fn during(event: &Event, later: &VecDeque<Msg>) -> bool {
    match event {
        event if event.goes_first() => true,
        // They add to what the turn has, or choose what it asks next.
        Event::Model(_)
        | Event::Children(_)
        | Event::Prompt { .. }
        | Event::Attach(_)
        | Event::TakeBack => later.is_empty(),
        // Mail to a running child must never wait behind unrelated deferred
        // events or the recipient may finish before it is queued (#919).
        Event::OperatorMail { .. }
        | Event::OperatorAnswer { .. }
        | Event::OperatorChose { .. }
        | Event::Task(_) => true,
        Event::WayOut { .. } => false,
        // They rewrite or end the conversation the turn is in.
        Event::Compact { .. }
        | Event::Rewind { .. }
        | Event::SessionEnd { .. }
        | Event::Resumed
        | Event::SessionStart
        | Event::Configure(_) => false,
        // They show, record or add, and take nothing away.
        Event::ListApprovals
        | Event::ShowModes
        | Event::Loaded { .. }
        | Event::Settled { .. }
        | Event::Uncertain(_)
        | Event::Work(_)
        | Event::AuthChanged { .. }
        | Event::Goal { .. }
        | Event::Instructions(_)
        | Event::Profiles(_) => false,
        // The host's and the driver's own, never typed.
        Event::Tick { .. }
        | Event::TickBeside { .. }
        | Event::Verdict { .. }
        | Event::ModelText { .. }
        | Event::ModelCall { .. }
        | Event::ModelCalls { .. }
        | Event::ModelUsage { .. }
        | Event::ModelFailed { .. }
        | Event::ModelDone { .. }
        | Event::ModelItems { .. }
        | Event::ItemsDropped { .. }
        | Event::ToolOutput { .. }
        | Event::ToolReturned { .. }
        | Event::Weighed { .. }
        | Event::Digested { .. }
        | Event::Rewound { .. }
        | Event::Cut { .. }
        | Event::Sealed { .. }
        | Event::Counted { .. }
        | Event::Starting { .. }
        | Event::OwedRenewed { .. } => false,
        // Caught by the guard above.
        Event::Interrupt { .. }
        | Event::Revoke { .. }
        | Event::Mode(_)
        | Event::AllowOpen { .. } => true,
    }
}

/// `/work drop N` as the engine's event: it takes a folder back, so it does
/// not wait for the turn.
fn dropped(words: &str) -> Option<Event> {
    let id = words.trim().strip_prefix("drop ")?.trim().parse().ok()?;
    Some(Event::Work(WorkAsk::Drop { id }))
}

/// What the operator sent that the worker could not take yet.
#[derive(Default)]
pub(super) struct Waiting {
    /// What waits for the turn to end, in order.
    pub later: VecDeque<Msg>,
    /// The skills a prompt named: they are loaded before the next request,
    /// which that prompt goes with (#1669).
    pub named: Vec<String>,
    routes: Routes,
}

/// Which stops reach each box. A queued verdict can open a new box during
/// a call, so follow both the pump's views and the ones shown beside it.
#[derive(Default)]
struct Routes {
    parents: BTreeMap<AgentId, AgentId>,
    open: BTreeMap<RequestId, AgentId>,
}

impl Routes {
    fn saw(&mut self, views: &[View]) {
        for view in views {
            match view {
                View::AgentAdded {
                    agent,
                    parent: Some(parent),
                    ..
                } => {
                    self.parents.insert(*agent, *parent);
                }
                View::Asked { request, agent, .. } => {
                    self.open.insert(*request, *agent);
                }
                View::Closed { request, .. } => {
                    self.open.remove(request);
                }
                _ => {}
            }
        }
    }

    fn stopped(&self, request: RequestId, after: &[Msg]) -> bool {
        let owner = self.open.get(&request).copied();
        after.iter().any(|msg| match msg {
            Msg::Event(Event::Interrupt { agent }) => {
                // An unknown request never passes a stop.
                owner.is_none()
                    || std::iter::successors(owner, |id| self.parents.get(id).copied())
                        .any(|id| id == *agent)
            }
            _ => false,
        })
    }
}

impl Waiting {
    pub(super) fn opened(views: Vec<View>, seen: &Post<Vec<View>>) -> Self {
        let mut waiting = Self::default();
        waiting.routes.saw(&views);
        drop(seen.send(views));
        waiting
    }
}

/// Sample at admission, not at the last idle wake or the next pump.
pub(super) fn push(event: Event, driver: &mut Driver, clock: Clock) {
    if matches!(
        event,
        Event::OperatorAnswer { .. } | Event::OperatorChose { .. }
    ) {
        driver.push_time(clock.now());
    }
    driver.push(event);
}

/// Take what the operator sent between two steps of a turn. A stop goes
/// before everything, including replies.
fn hear(msg: Msg, driver: &mut Driver, cancel: &Cancels, waiting: &mut Waiting, clock: Clock) {
    match msg {
        Msg::Event(Event::Interrupt { agent }) => {
            cancel.settle(agent);
            driver.interrupt(agent);
        }
        Msg::Event(event) if event.goes_first() => driver.ahead(event),
        Msg::Event(event) if during(&event, &waiting.later) => push(event, driver, clock),
        Msg::Named(skills) if waiting.later.is_empty() => waiting.named.extend(skills),
        // The driver's own, already looked at.
        Msg::Wake => {}
        Msg::Work(words) => match dropped(&words) {
            Some(event) => driver.ahead(event),
            None => waiting.later.push_back(Msg::Work(words)),
        },
        msg => waiting.later.push_back(msg),
    }
}

/// A stop is kept for [`hear`], which puts the flags down after this step.
/// A reply heard behind it must not grant anything before the stop applies.
fn beside(msg: Msg, waiting: &mut Waiting, after: &mut Vec<Msg>) -> Option<Event> {
    let Waiting {
        later,
        named,
        routes,
    } = waiting;
    match msg {
        stop @ Msg::Event(Event::Interrupt { .. }) => after.push(stop),
        reply @ Msg::Event(
            Event::OperatorAnswer { request, .. } | Event::OperatorChose { request, .. },
        ) if routes.stopped(request, after) => after.push(reply),
        Msg::Event(event) if event.goes_first() => return Some(event),
        Msg::Event(event) if during(&event, later) => return Some(event),
        Msg::Named(skills) if later.is_empty() => named.extend(skills),
        Msg::Work(words) if dropped(&words).is_some() => return dropped(&words),
        msg => later.push_back(msg),
    }
    None
}

/// What the driver hears of `msg`. A kept stop and a named skill need the
/// loop's top: no request leaves until the step returns (#1837).
fn heard(msg: Msg, waiting: &mut Waiting, after: &mut Vec<Msg>) -> Heard {
    let before = (waiting.named.len(), after.len());
    match beside(msg, waiting, after) {
        Some(event) => Heard::Event(event),
        None if (waiting.named.len(), after.len()) != before => Heard::Yield,
        None => Heard::Woken,
    }
}

/// The worker's side of the terminal during one step.
pub(super) struct Ear<'a> {
    pub from: &'a Receiver<Msg>,
    pub seen: &'a Post<Vec<View>>,
    pub cancel: &'a Cancels,
    pub waiting: &'a mut Waiting,
    /// The session's goal: in a turn, what the operator says of it holds at
    /// once (#1600).
    pub goal: &'a super::goal::Held,
    /// The engine's clock (#1828), and what puts [`Msg::Wake`] in `from`
    /// for what the driver's threads send.
    pub pulse: &'a (super::Clock, super::Wake),
}

impl Ear<'_> {
    /// Take everything already waiting between two steps.
    pub fn drain(&mut self, driver: &mut Driver) {
        while let Ok(msg) = self.from.try_recv() {
            if let Some(msg) = self.goal.heard(msg, self.seen) {
                hear(msg, driver, self.cancel, self.waiting, self.pulse.0);
            }
        }
    }

    /// One step of the driver. A stop heard during it is given to the driver
    /// after it, before the next call: the terminal has already cancelled
    /// the work.
    pub fn pump(
        self,
        driver: &mut Driver,
        engine: &mut Engine,
        ports: &mut Ports<'_>,
    ) -> Option<Vec<View>> {
        let mut after = Vec::new();
        // The driver calls `show` and `next` in turn on this thread.
        let waiting = RefCell::new(self.waiting);
        let (goal, seen) = (self.goal, self.seen);
        let clock = self.pulse.0;
        let mut next = |due: Option<u64>| {
            // The worker holds a sender of its own, so this does not end.
            let msg = match due {
                Some(at) => {
                    let wait = at.saturating_sub(clock.now());
                    self.from.recv_timeout(Duration::from_millis(wait))
                }
                None => self.from.recv().map_err(RecvTimeoutError::from),
            };
            let msg = match msg {
                Ok(msg) => msg,
                Err(RecvTimeoutError::Timeout) => return Heard::Due,
                Err(RecvTimeoutError::Disconnected) => return Heard::Yield,
            };
            match goal.heard(msg, seen) {
                Some(Msg::Wake) | None => Heard::Woken,
                Some(msg) => heard(msg, &mut waiting.borrow_mut(), &mut after),
            }
        };
        let mut now = || clock.now();
        let mut show = |views: Vec<View>| {
            waiting.borrow_mut().routes.saw(&views);
            drop(self.seen.send(views));
        };
        let mut aside = Aside {
            heard: &mut next,
            show: &mut show,
            wake: self.pulse.1.clone(),
            now: &mut now,
        };
        let shown = driver.pump_beside(engine, ports, Some(&mut aside));
        let waiting = waiting.into_inner();
        if let Some(views) = &shown {
            waiting.routes.saw(views);
        }
        for msg in after {
            hear(msg, driver, self.cancel, waiting, clock);
        }
        shown
    }
}

/// Whether a batch of views ends the main turn, and how.
pub(super) fn main_ended(views: &[View]) -> Option<Ended> {
    views.iter().find_map(|view| match view {
        View::TurnEnded { agent, how } if *agent == AgentId::MAIN => Some(*how),
        _ => None,
    })
}

#[cfg(test)]
mod answers;
#[cfg(test)]
mod mail_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use writfold_harness::event::Mode;

    /// A stop heard beside running work, of the main agent or of a child
    /// while the main turn goes on, waits for the step to end also with
    /// nothing before it, and then puts the flags down.
    #[test]
    fn a_stop_heard_beside_work_is_kept_for_after_the_step() {
        for agent in [AgentId::MAIN, AgentId(1)] {
            let (mut waiting, mut stops) = (Waiting::default(), Vec::new());
            let stop = Msg::Event(Event::Interrupt { agent });
            assert_eq!(beside(stop, &mut waiting, &mut stops), None);
            let revoke = Msg::Event(Event::Revoke { approval: 1 });
            assert!(beside(revoke, &mut waiting, &mut stops).is_some());
            let (mut driver, cancel) = (Driver::default(), Cancels::default());
            cancel.stop(agent, &[agent]);
            for stop in stops {
                hear(stop, &mut driver, &cancel, &mut waiting, Clock::from(0));
            }
            let up = cancel.flag(agent);
            assert!(!up.load(std::sync::atomic::Ordering::Relaxed), "{agent:?}");
            assert!(driver.has_events());
        }
    }

    #[test]
    fn what_takes_away_is_heard_at_once_and_goes_first() {
        use writfold_core::native::task::Stopper;
        use writfold_harness::event::TaskEvent;
        let agent = AgentId::MAIN;
        let take = [
            Event::Interrupt { agent },
            Event::Revoke { approval: 1 },
            Event::Mode(Mode::Confirm),
            Event::AllowOpen { keep: false },
            Event::Work(WorkAsk::Drop { id: 1 }),
            Event::Work(WorkAsk::Gone { path: "/a".into() }),
            Event::Task(TaskEvent::Stop {
                id: 1,
                by: Stopper::Operator,
            }),
        ];
        for event in take {
            assert!(
                event.goes_first() && during(&event, &VecDeque::new()),
                "{event:?}"
            );
        }
        assert_eq!(
            dropped("drop 3"),
            Some(Event::Work(WorkAsk::Drop { id: 3 }))
        );
        assert_eq!(dropped("/a"), None);
    }

    fn sample_task_events() -> [Event; 4] {
        use writfold_core::native::task::{How, Stopper};
        use writfold_harness::event::TaskEvent;
        [
            Event::Task(TaskEvent::Start {
                id: 1,
                owner: AgentId::MAIN,
                command: "cargo test".into(),
                why: "verify".into(),
                marked: true,
                attended: true,
                started_ms: 100,
            }),
            Event::Task(TaskEvent::Output {
                id: 1,
                lines: 3,
                last_line: "running 3 tests".into(),
            }),
            Event::Task(TaskEvent::End {
                id: 1,
                how: How::Exit {
                    code: 0,
                    whole: true,
                },
                ended_ms: 200,
            }),
            Event::Task(TaskEvent::Stop {
                id: 2,
                by: Stopper::Operator,
            }),
        ]
    }

    /// #1913: `Event::Task(_)` (`Start`, `Output`, `End`, `Stop`) arriving
    /// during an active turn is delivered immediately (never queued behind
    /// `waiting.later`) and updates the engine live without starting a wake
    /// turn mid-turn.
    #[test]
    fn task_events_deliver_live_during_active_turn_without_mid_turn_wake() {
        use writfold_harness::{
            event::{Command, TaskConfig, TaskEvent, TaskView},
            turn::Phase,
        };
        let mut waiting = Waiting::default();
        waiting
            .later
            .push_back(Msg::Event(Event::Compact { asked: None }));
        let mut after = Vec::new();
        let events = sample_task_events();
        for ev in &events {
            assert!(during(ev, &waiting.later), "{ev:?} must pass during()");
            assert_eq!(
                beside(Msg::Event(ev.clone()), &mut waiting, &mut after).as_ref(),
                Some(ev),
                "{ev:?} must deliver beside()"
            );
        }
        assert_eq!(waiting.later.len(), 1);
        assert!(after.is_empty());

        let (mut engine, _) = Engine::new();
        engine.step(Event::Task(TaskEvent::Configure(TaskConfig {
            on: true,
            ..TaskConfig::default()
        })));
        engine.step(Event::SessionStart);
        let _ = engine.step(Event::Prompt {
            agent: AgentId::MAIN,
            text: "work".into(),
            blocks: Vec::new(),
        });
        assert_ne!(engine.phase(AgentId::MAIN), Some(Phase::Idle));

        let (mut started, mut output, mut ended, mut woke) = (false, false, false, false);
        for ev in events.into_iter().take(3) {
            for cmd in engine.step(ev) {
                match cmd {
                    Command::Show(View::Task(TaskView::Started { id: 1, .. })) => started = true,
                    Command::Show(View::Task(TaskView::Output {
                        id: 1, lines: 3, ..
                    })) => output = true,
                    Command::Show(View::Task(TaskView::Ended { id: 1, .. })) => ended = true,
                    Command::Show(View::Task(TaskView::Woken { .. })) | Command::Request { .. } => {
                        woke = true;
                    }
                    _ => {}
                }
            }
        }
        assert!(started && output && ended);
        assert!(!woke, "must not start a wake turn mid-turn");
    }
}
