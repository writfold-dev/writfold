//! One step of the session: a command that is owed, a call that starts, an
//! event, or, with nothing to apply, a wait for what is out (#1837).
use super::{Aside, Driver, Ports, aside};
use crate::{
    engine::Engine,
    event::{Event, View},
    tool::failed,
};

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
            self.ahead(Event::Work(crate::event::WorkAsk::Gone { path }));
        }
        for command in std::mem::take(&mut self.held) {
            self.carry_out(command, engine, ports, &mut shown);
        }
        self.flights.drain(&mut Vec::new());
        let first = self.queue.iter().any(Event::goes_first);
        // Keep arrivals withdrawable behind earlier events. Once the adapter
        // accepts an answer, apply the whole group before the edge can stop
        // it. Commands produced by the group queue their own events after it.
        if self.queue.is_empty() && self.land(ports, (false, aside.as_deref_mut())) {
            for event in std::mem::take(&mut self.queue) {
                self.apply(event, engine, ports, &mut shown);
            }
            return Some(shown);
        }
        if !first && let Some(call) = self.runs.pop_front() {
            if engine.passed_by_session(&call) {
                let starting = Event::Starting {
                    agent: call.agent,
                    call: call.id,
                };
                self.note(&starting, ports.journal.as_deref_mut(), &mut shown);
                for command in engine.step(starting) {
                    self.carry_out(command, engine, ports, &mut shown);
                }
            }
            match engine.at_start(&call) {
                Ok(allowed) => self.run((&call, &allowed), engine, ports, (aside, &mut shown)),
                Err(why) => self.push(Event::ToolReturned {
                    call: call.id,
                    outcome: failed(why),
                }),
            }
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
        self.apply(event, engine, ports, &mut shown);
        Some(shown)
    }

    fn apply(
        &mut self,
        event: Event,
        engine: &mut Engine,
        ports: &mut Ports<'_>,
        shown: &mut Vec<View>,
    ) {
        let event = aside::told(event, ports.tools);
        self.note(&event, ports.journal.as_deref_mut(), shown);
        for command in engine.step(event) {
            self.carry_out(command, engine, ports, shown);
        }
        if !engine.compacting() {
            self.digest = None;
        }
        self.flights.withdraw(engine, ports.model);
    }

    /// With nothing to apply: let requests leave, and wait for one thing
    /// while any is out. False when nothing is out and nothing waits.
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
        let did = self.launch(ports, (false, wake));
        shown.extend(self.flights.full());
        if !self.flights.busy() {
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
