//! One step of the session: a command that is owed, a call that starts, an
//! event, or, with nothing to apply, a wait for what is out (#919, #1837).
use super::{Aside, Driver, Ports};
use crate::{engine::Engine, event::View};

impl Driver {
    /// The same, hearing the operator while a request or a call is out.
    pub fn pump_beside(
        &mut self,
        engine: &mut Engine,
        ports: &mut Ports<'_>,
        mut aside: Option<&mut Aside<'_>>,
    ) -> Option<Vec<View>> {
        self.yielded = false;
        let mut shown = Vec::new();
        for text in ports.tools.notices() {
            let agent = crate::id::AgentId::MAIN;
            shown.push(View::Notice { agent, text });
        }
        for path in ports.tools.lost_work() {
            self.ahead(crate::event::Event::Work(crate::event::WorkAsk::Gone {
                path,
            }));
        }
        self.retry_held(engine, ports, &mut shown);
        if self.drain_tool_events(engine, ports, (aside.as_deref_mut(), &mut shown)) {
            return Some(shown);
        }
        let first = self.queue.iter().any(crate::event::Event::goes_first);
        let beside = !self.running.is_empty();
        // Keep arrivals withdrawable behind earlier events. Once the adapter
        // accepts an answer, apply the whole group before the edge can stop
        // it. Commands produced by the group queue their own events after it.
        if self.queue.is_empty() && self.land(ports, (beside, aside.as_deref_mut())) {
            for event in std::mem::take(&mut self.queue) {
                self.apply_live(event, engine, ports, (None, &mut shown));
            }
            return Some(shown);
        }
        if !first && self.start_eligible(engine, ports, (aside.as_deref_mut(), &mut shown)) {
            return Some(shown);
        }
        let Some(event) = self.queue.pop_front() else {
            let did = if self.digest.is_some() {
                self.ask_digest(engine, ports, aside)
            } else {
                self.send_and_wait(engine, ports, (aside, &mut shown))
            };
            return (did || !shown.is_empty()).then_some(shown);
        };
        self.apply_live(event, engine, ports, (None, &mut shown));
        Some(shown)
    }

    /// With nothing to apply: let requests leave, and wait for one thing
    /// while any request or background tool call is out. False when nothing is
    /// out and nothing waits.
    fn send_and_wait(
        &mut self,
        engine: &Engine,
        ports: &mut Ports<'_>,
        (aside, shown): (Option<&mut Aside<'_>>, &mut Vec<View>),
    ) -> bool {
        let wake = aside.as_ref().map(|a| a.wake.clone());
        if self.yielded {
            return true;
        }
        let beside = !self.running.is_empty();
        let did = self.launch(ports, (beside, wake));
        shown.extend(self.flights.full());
        if !self.flights.busy() && self.running.is_empty() {
            return did;
        }
        if !self.flights.has_arrivals() && self.queue.is_empty() {
            match aside {
                Some(aside) => {
                    let heard = (aside.heard)(self.due(engine));
                    self.heard(heard, aside);
                }
                None => self.flights.wait(),
            }
        }
        true
    }
}
