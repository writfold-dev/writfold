//! Hearing the operator while a turn runs (#871, #872): between its steps,
//! and while a request or a call is out.
use super::Msg;
use crate::cancels::Cancels;
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, Sender};
use writfold_harness::{
    drive::{Aside, Driver, Ports},
    engine::Engine,
    event::{Event, View},
};

/// Whether an event of the operator's counts in the middle of a turn. The
/// rest waits for its end.
fn during(event: &Event) -> bool {
    matches!(
        event,
        Event::Mode(_)
            | Event::AllowOpen { .. }
            | Event::Model(_)
            | Event::Children(_)
            | Event::Prompt { .. }
            | Event::Attach(_)
            | Event::TakeBack
            | Event::OperatorMail { .. }
    )
}

/// Take what the operator sent between two steps of a turn. A stop goes
/// before everything; what is behind something that waits, waits too.
pub(super) fn hear(
    msg: Msg,
    driver: &mut Driver,
    cancel: &Cancels,
    (later, named): (&mut VecDeque<Msg>, &mut Vec<String>),
) {
    match msg {
        Msg::Event(Event::Interrupt { agent }) => {
            cancel.settle(agent);
            driver.interrupt(agent);
        }
        Msg::Event(event) if later.is_empty() && during(&event) => driver.push(event),
        Msg::Named(skills) if later.is_empty() => named.extend(skills),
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
    /// The skills a prompt named: they are loaded before the next request,
    /// which that prompt goes with (#1669).
    pub named: &'a mut Vec<String>,
    /// The session's goal: in a turn, what the operator says of it holds at
    /// once (#1600).
    pub goal: &'a super::goal::Held,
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
        let (later, named) = (&mut *self.later, &mut *self.named);
        let (goal, seen) = (self.goal, self.seen);
        let mut heard = |wait| match goal.heard(self.from.recv_timeout(wait).ok()?, seen)? {
            Msg::Event(event) if later.is_empty() && during(&event) => Some(event),
            Msg::Named(skills) if later.is_empty() => {
                named.extend(skills);
                None
            }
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
            hear(
                stop,
                driver,
                self.cancel,
                (&mut *self.later, &mut *self.named),
            );
        }
        shown
    }
}
