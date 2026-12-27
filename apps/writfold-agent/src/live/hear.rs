//! Hearing the operator while a turn runs (#871, #872): between its steps,
//! and while a request or a call is out.
use super::Msg;
use crate::cancels::Cancels;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;
use writfold_harness::{
    drive::{Aside, Driver, Heard, Ports},
    engine::Engine,
    event::{Event, View, WorkAsk},
    id::AgentId,
    turn::Ended,
};

/// Whether an event counts in the middle of a turn. What may take something
/// away does ([`Event::goes_first`]). Every other one is named here, so that
/// a new one is not left to the turn's end by being forgotten.
fn during(event: &Event) -> bool {
    match event {
        event if event.goes_first() => true,
        // They add to what the turn has, or choose what it asks next.
        Event::Model(_)
        | Event::Children(_)
        | Event::Prompt { .. }
        | Event::Attach(_)
        | Event::TakeBack
        | Event::OperatorMail { .. } => true,
        // An answer to a box or a question: what waits on it does not start
        // without it, whenever it is read.
        Event::OperatorAnswer { .. } | Event::OperatorChose { .. } | Event::WayOut { .. } => false,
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
        | Event::Instructions(_)
        | Event::Profiles(_) => false,
        // The host's and the driver's own, never typed.
        Event::Tick { .. }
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
        | Event::Starting { .. } => false,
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
}

/// Take what the operator sent between two steps of a turn. A stop goes
/// before everything; what is behind something that waits, waits too.
pub(super) fn hear(msg: Msg, driver: &mut Driver, cancel: &Cancels, waiting: &mut Waiting) {
    match msg {
        Msg::Event(Event::Interrupt { agent }) => {
            cancel.settle(agent);
            driver.interrupt(agent);
        }
        Msg::Event(event) if event.goes_first() => driver.ahead(event),
        Msg::Event(event) if waiting.later.is_empty() && during(&event) => driver.push(event),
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

/// What of `msg`, heard while work is out, the driver takes at once. A stop
/// is not: it is kept in `stops` for [`hear`], which puts the flags down.
fn beside(
    msg: Msg,
    later: &mut VecDeque<Msg>,
    named: &mut Vec<String>,
    stops: &mut Vec<Msg>,
) -> Option<Event> {
    match msg {
        stop @ Msg::Event(Event::Interrupt { .. }) => stops.push(stop),
        Msg::Event(event) if event.goes_first() => return Some(event),
        Msg::Event(event) if later.is_empty() && during(&event) => return Some(event),
        Msg::Named(skills) if later.is_empty() => named.extend(skills),
        Msg::Work(words) if dropped(&words).is_some() => return dropped(&words),
        msg => later.push_back(msg),
    }
    None
}

/// What the driver hears of `msg`. A kept stop and a named skill need the
/// loop's top: no request leaves until the step returns (#1837).
fn heard(
    msg: Msg,
    later: &mut VecDeque<Msg>,
    named: &mut Vec<String>,
    stops: &mut Vec<Msg>,
) -> Heard {
    let before = (named.len(), stops.len());
    match beside(msg, later, named, stops) {
        Some(event) => Heard::Event(event),
        None if (named.len(), stops.len()) != before => Heard::Yield,
        None => Heard::Woken,
    }
}

/// The worker's side of the terminal during one step.
pub(super) struct Ear<'a> {
    pub from: &'a Receiver<Msg>,
    pub seen: &'a Sender<Vec<View>>,
    pub cancel: &'a Cancels,
    pub waiting: &'a mut Waiting,
    /// The session's goal: in a turn, what the operator says of it holds at
    /// once (#1600).
    pub goal: &'a super::goal::Held,
    /// Puts [`Msg::Wake`] in `from`, for what the driver's threads send.
    pub wake: &'a Arc<dyn Fn() + Send + Sync>,
    /// When the session began: the engine's clock (#1828).
    pub began: std::time::Instant,
}

impl Ear<'_> {
    /// One step of the driver. A stop heard during it is given to the driver
    /// after it, before the next call: the terminal has already cancelled
    /// the work.
    pub fn pump(
        self,
        driver: &mut Driver,
        engine: &mut Engine,
        ports: &mut Ports<'_>,
    ) -> Option<Vec<View>> {
        let mut stops = Vec::new();
        let Waiting { later, named } = &mut *self.waiting;
        let (goal, seen) = (self.goal, self.seen);
        let began = self.began;
        let mut next = |due: Option<u64>| {
            // The worker holds a sender of its own, so this does not end.
            let msg = match due {
                Some(at) => {
                    let wait = at.saturating_sub(super::millis(began));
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
                Some(msg) => heard(msg, later, named, &mut stops),
            }
        };
        let mut now = || super::millis(began);
        let mut show = |views| drop(self.seen.send(views));
        let mut aside = Aside {
            heard: &mut next,
            show: &mut show,
            wake: self.wake.clone(),
            now: &mut now,
        };
        let shown = driver.pump_beside(engine, ports, Some(&mut aside));
        for stop in stops {
            hear(stop, driver, self.cancel, self.waiting);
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
            let Waiting { later, named } = &mut waiting;
            let stop = Msg::Event(Event::Interrupt { agent });
            assert_eq!(beside(stop, later, named, &mut stops), None);
            let revoke = Msg::Event(Event::Revoke { approval: 1 });
            assert!(beside(revoke, later, named, &mut stops).is_some());
            let (mut driver, cancel) = (Driver::default(), Cancels::default());
            cancel.stop(agent, &[agent]);
            for stop in stops {
                hear(stop, &mut driver, &cancel, &mut waiting);
            }
            let up = cancel.flag(agent);
            assert!(!up.load(std::sync::atomic::Ordering::Relaxed), "{agent:?}");
            assert!(driver.has_events());
        }
    }

    #[test]
    fn what_takes_away_is_heard_at_once_and_goes_first() {
        let agent = AgentId::MAIN;
        let take = [
            Event::Interrupt { agent },
            Event::Revoke { approval: 1 },
            Event::Mode(Mode::Confirm),
            Event::AllowOpen { keep: false },
            Event::Work(WorkAsk::Drop { id: 1 }),
            Event::Work(WorkAsk::Gone { path: "/a".into() }),
        ];
        for event in take {
            assert!(event.goes_first() && during(&event), "{event:?}");
        }
        assert_eq!(
            dropped("drop 3"),
            Some(Event::Work(WorkAsk::Drop { id: 3 }))
        );
        assert_eq!(dropped("/a"), None);
    }
}
