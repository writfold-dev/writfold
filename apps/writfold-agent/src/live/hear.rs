//! Hearing the operator while a turn runs (#871, #872): between its steps,
//! and while a request or a call is out.
use super::Msg;
use crate::cancels::Cancels;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::time::Instant;
use writfold_harness::{
    drive::{Aside, Driver, Ports},
    engine::Engine,
    event::{Event, TaskFact, View},
};

/// Whether an event of the operator's counts in the middle of a turn. The
/// rest waits for its end.
fn during(event: &Event) -> bool {
    matches!(
        event,
        Event::Mode(_)
            | Event::Model(_)
            | Event::Children(_)
            | Event::Prompt { .. }
            | Event::TakeBack
            | Event::OperatorMail { .. }
    ) || matches!(event, Event::Task(fact) if matches!(**fact, TaskFact::Stop { .. }))
}

/// Nothing came: the time is told, and a session at rest may wake.
pub(super) fn tick(
    driver: &mut Driver,
    engine: &Engine,
    (began, occupied): (Instant, &AtomicBool),
) {
    let ms = u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX);
    driver.beat(ms, engine);
    rest(driver, engine, occupied.load(Ordering::SeqCst));
}

/// A session at rest: a task that ended may start a turn, unless something
/// of the operator's waits (#989). The engine judges the rest.
pub(crate) fn rest(driver: &mut Driver, engine: &Engine, occupied: bool) {
    if !occupied && driver.idle() && engine.wake_due() {
        driver.push(Event::Task(Box::new(TaskFact::Wake)));
    }
}

/// Take what the operator sent between two steps of a turn. A stop goes
/// before everything; what is behind something that waits, waits too.
pub(super) fn hear(msg: Msg, driver: &mut Driver, cancel: &Cancels, later: &mut VecDeque<Msg>) {
    match msg {
        Msg::Event(Event::Interrupt { agent }) => {
            cancel.settle(agent);
            driver.interrupt(agent);
        }
        Msg::Event(event) if later.is_empty() && during(&event) => driver.push(event),
        msg => later.push_back(msg),
    }
}

/// The worker's side of the terminal during one step.
pub(super) struct Ear<'a> {
    pub from: &'a Receiver<Msg>,
    pub seen: &'a Sender<Vec<View>>,
    pub cancel: &'a Cancels,
    /// What waits for the turn to end, in order.
    pub later: &'a mut VecDeque<Msg>,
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
        let later = &mut *self.later;
        let mut heard = |wait| match self.from.recv_timeout(wait).ok()? {
            Msg::Event(event) if later.is_empty() && during(&event) => Some(event),
            stop @ Msg::Event(Event::Interrupt { .. }) => {
                stops.push(stop);
                None
            }
            msg => {
                later.push_back(msg);
                None
            }
        };
        let mut show = |views| drop(self.seen.send(views));
        let mut aside = Aside {
            heard: &mut heard,
            show: &mut show,
        };
        let shown = driver.pump_beside(engine, ports, Some(&mut aside));
        for stop in stops {
            hear(stop, driver, self.cancel, self.later);
        }
        shown
    }
}
