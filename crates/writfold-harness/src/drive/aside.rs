//! Hearing the operator and the providers while work is out (#871, #872,
//! #1837). A running call has a thread of its own; this one goes on
//! applying events, landing answers and letting requests leave. The engine
//! sees one event at a time, in the order the journal holds, so a replay is
//! the same session: only the performing overlaps.
//!
//! A call may be changing the tree and the knowledge base, so nothing that
//! reads them is judged meanwhile: every consultation but `mail-deliver`
//! (and `model-request`, as a request leaves) waits for the call to end.
use super::flights::{Came, Post, Wake};
use super::{Driver, Ports};
use crate::event::{Named, Wanted};
use crate::id::AgentId;
use crate::port::Tools;
use crate::{
    engine::Engine,
    event::{Command, Event, View},
    port::{Asked, Journal},
    site::Site,
    tool::{Allowed, Call, Outcome, Tool},
};

#[cfg(test)]
mod clocks;

/// What the edge heard while the driver waited.
#[derive(Debug, Eq, PartialEq)]
pub enum Heard {
    /// An event that may be applied now.
    Event(Event),
    /// Only look again at what the driver's own threads sent.
    Woken,
    /// The time [`Aside::heard`] was given has come.
    Due,
    /// The edge has work of its own between two steps: no request leaves
    /// until it had it.
    Yield,
}

/// What the edge gives and takes while work is out.
pub struct Aside<'a> {
    /// Wait for the next thing, and no longer than until the clock reads
    /// the time given, in [`Aside::now`]'s milliseconds; with none, with no
    /// end.
    pub heard: &'a mut dyn FnMut(Option<u64>) -> Heard,
    pub show: &'a mut dyn FnMut(Vec<View>),
    /// Makes `heard` return: called after the driver's channel got a thing.
    pub wake: Wake,
    /// The time, for the engine (#1828).
    pub now: &'a mut dyn FnMut() -> u64,
}

/// The work is said to be over also when it panicked.
struct Over(Post);

impl Drop for Over {
    fn drop(&mut self) {
        self.0.send(Came::Over);
    }
}

impl Driver {
    fn unasked(&self) -> Vec<crate::id::Consult> {
        self.held
            .iter()
            .filter_map(|command| match command {
                Command::Consult { consult, .. } => Some(*consult),
                Command::Request { .. }
                | Command::Cut { .. }
                | Command::Weigh { .. }
                | Command::Digest { .. }
                | Command::Rewind { .. }
                | Command::Settle { .. }
                | Command::Ask { .. }
                | Command::Tree { .. }
                | Command::HeldIn
                | Command::Seal { .. }
                | Command::Dispatch { .. }
                | Command::Cancel { .. }
                | Command::Use { .. }
                | Command::Grants { .. }
                | Command::Work(_)
                | Command::Show(_)
                | Command::Release(_)
                | Command::Loaded { .. }
                | Command::Count { .. }
                | Command::StopTask { .. } => None,
            })
            .collect()
    }

    /// Keep the IDs on the last tick even when the next pump has already
    /// drained the held commands by the time it applies that tick.
    pub(super) fn stamp(&mut self, aside: Option<&mut Aside<'_>>) {
        if let Some(aside) = aside {
            self.clock = None;
            let now_ms = (aside.now)();
            let unasked = self.unasked();
            if unasked.is_empty() {
                self.push_time(now_ms);
            } else {
                self.push(Event::TickBeside { now_ms, unasked });
            }
        }
    }

    pub(super) fn due(&self, engine: &Engine) -> Option<u64> {
        // A stop waits for the command; a tick behind it cannot be applied.
        if matches!(self.queue.front(), Some(Event::Interrupt { .. })) {
            return None;
        }
        engine.expires_beside(&self.unasked())
    }

    /// Put what the edge heard where the driver takes it from.
    pub(super) fn heard(&mut self, heard: Heard, aside: &mut Aside<'_>) {
        match heard {
            Heard::Event(Event::Interrupt { agent }) => self.interrupt(agent),
            Heard::Event(event) => {
                self.stamp(Some(aside));
                match event.goes_first() {
                    true => self.ahead(event),
                    false => self.push(event),
                }
            }
            Heard::Woken => {}
            Heard::Due => self.stamp(Some(aside)),
            Heard::Yield => self.yielded = true,
        }
    }

    /// Run one call, its rows shown as they come, the session going on
    /// beside it.
    pub(super) fn ran(
        &mut self,
        (tool, call, allowed): (&dyn Tool, &Call, &Allowed),
        engine: &mut Engine,
        ports: &mut Ports<'_>,
        (aside, shown): (Option<&mut Aside<'_>>, &mut Vec<View>),
    ) -> Outcome {
        let tools = ports.tools;
        let places = tools.places();
        let post = self.flights.post(aside.as_ref().map(|a| a.wake.clone()));
        std::thread::scope(|scope| {
            let working = scope.spawn(move || {
                let over = Over(post);
                let mut row = |chunk: &str| {
                    let event = Event::ToolOutput {
                        call: call.id,
                        chunk: chunk.to_owned(),
                    };
                    over.0.send(Came::Row(event));
                };
                tools.ready(&mut row);
                crate::tool::perform(tool, call, (allowed, places), &mut row)
            });
            self.attend(engine, ports, (aside, shown));
            match working.join() {
                Ok(done) => done,
                Err(why) => std::panic::resume_unwind(why),
            }
        })
    }

    /// Go on with the session until the running call says it is over.
    fn attend(
        &mut self,
        engine: &mut Engine,
        ports: &mut Ports<'_>,
        (mut aside, shown): (Option<&mut Aside<'_>>, &mut Vec<View>),
    ) {
        loop {
            let mut rows = Vec::new();
            let over = self.flights.drain(&mut rows);
            for row in rows {
                let row = told(row, ports.tools);
                self.apart(row, engine, ports, (aside.as_deref_mut(), shown));
            }
            if over {
                return;
            }
            // An edge with a stop of its own to give takes no answer first.
            let mut did = self.queue.is_empty()
                && !self.yielded
                && self.land(ports, (true, aside.as_deref_mut()));
            // A stop waits for the call, and everything behind it with it.
            while !matches!(self.queue.front(), None | Some(Event::Interrupt { .. })) {
                let Some(event) = self.queue.pop_front() else {
                    break;
                };
                let event = told(event, ports.tools);
                self.apart(event, engine, ports, (aside.as_deref_mut(), shown));
                did = true;
            }
            let stopped = matches!(self.queue.front(), Some(Event::Interrupt { .. }));
            if !stopped && !self.yielded {
                let wake = aside.as_ref().map(|a| a.wake.clone());
                did |= self.launch(ports, (true, wake));
            }
            if did {
                continue;
            }
            match aside.as_deref_mut() {
                Some(aside) => {
                    let due = self.due(engine);
                    let heard = (aside.heard)(due);
                    self.heard(heard, aside);
                }
                None => self.flights.wait(),
            }
        }
    }

    /// A tick queued as one command finished can be applied beside the
    /// next. Keep both sets of consultations and count each ID once.
    fn beside_tick(&self, event: Event) -> Event {
        let (now_ms, mut unasked) = match event {
            Event::Tick { now_ms } => (now_ms, Vec::new()),
            Event::TickBeside { now_ms, unasked } => (now_ms, unasked),
            Event::Prompt { .. }
            | Event::Attach(_)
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
            | Event::Interrupt { .. }
            | Event::OperatorMail { .. }
            | Event::TakeBack
            | Event::SessionStart
            | Event::Profiles(_)
            | Event::Children(_)
            | Event::Instructions(_)
            | Event::Configure(_)
            | Event::SessionEnd { .. }
            | Event::Compact { .. }
            | Event::Weighed { .. }
            | Event::Digested { .. }
            | Event::Rewind { .. }
            | Event::Rewound { .. }
            | Event::Cut { .. }
            | Event::Sealed { .. }
            | Event::OperatorAnswer { .. }
            | Event::OperatorChose { .. }
            | Event::WayOut { .. }
            | Event::Loaded { .. }
            | Event::Settled { .. }
            | Event::Uncertain(_)
            | Event::Mode(_)
            | Event::AllowOpen { .. }
            | Event::Revoke { .. }
            | Event::Starting { .. }
            | Event::OwedRenewed { .. }
            | Event::Work(_)
            | Event::ListApprovals
            | Event::ShowModes
            | Event::Model(_)
            | Event::AuthChanged { .. }
            | Event::Counted { .. }
            | Event::Goal { .. }
            | Event::Task(_)
            | Event::Resumed => return event,
        };
        unasked.extend(self.unasked());
        if unasked.is_empty() {
            return Event::Tick { now_ms };
        }
        unasked.sort_unstable();
        unasked.dedup();
        Event::TickBeside { now_ms, unasked }
    }

    /// Apply one event beside a running call. What it shows is shown now.
    fn apart(
        &mut self,
        event: Event,
        engine: &mut Engine,
        ports: &mut Ports<'_>,
        (aside, kept): (Option<&mut Aside<'_>>, &mut Vec<View>),
    ) {
        let event = self.beside_tick(event);
        let mut shown = Vec::new();
        self.note(&event, ports.journal.as_deref_mut(), &mut shown);
        for command in engine.step(event) {
            self.carry_beside(command, engine, ports, &mut shown);
        }
        if !engine.compacting() {
            self.digest = None;
        }
        self.flights.withdraw(engine, ports.model);
        match aside {
            Some(aside) => (aside.show)(shown),
            None => kept.append(&mut shown),
        }
    }

    /// Carry out what reads nothing a running call may be writing; the rest
    /// waits for it to end.
    fn carry_beside(
        &mut self,
        command: Command,
        engine: &Engine,
        ports: &mut Ports<'_>,
        shown: &mut Vec<View>,
    ) {
        match command {
            Command::Show(_)
            | Command::Release(_)
            | Command::Count { .. }
            | Command::Request { .. }
            | Command::Use { .. }
            | Command::Grants { .. }
            | Command::Ask { .. }
            | Command::Dispatch { .. }
            | Command::StopTask { .. } => self.carry_out(command, engine, ports, shown),
            Command::Consult {
                agent,
                site: Site::MailDeliver,
                consult,
                call: None,
                ..
            } => {
                let verdict = ports.policy.consult(Asked {
                    site: Site::MailDeliver,
                    agent,
                    call: None,
                    outcome: None,
                    said: None,
                });
                // A refusal may come from a file the call is half through.
                if verdict.decision == writfold_core::guard::Decision::Pass {
                    self.push(Event::Verdict {
                        agent,
                        site: Site::MailDeliver,
                        consult,
                        call: None,
                        verdict,
                    });
                } else {
                    self.held.push(command);
                }
            }
            Command::Consult { .. }
            | Command::Cut { .. }
            | Command::Weigh { .. }
            | Command::Digest { .. }
            | Command::Rewind { .. }
            | Command::Tree { .. }
            | Command::HeldIn
            | Command::Work(..)
            | Command::Seal { .. }
            | Command::Settle { .. }
            | Command::Loaded { .. }
            | Command::Cancel { .. } => self.held.push(command),
        }
    }

    /// Do `work`, which holds the model, hearing the operator meanwhile
    /// when there is an edge. Only what is shown is carried out.
    pub(super) fn beside<T: Send>(
        &mut self,
        work: impl FnOnce() -> T + Send,
        (engine, mut journal, tools): (&mut Engine, Option<&mut (dyn Journal + '_)>, &dyn Tools),
        aside: Option<&mut Aside<'_>>,
    ) -> T {
        let Some(aside) = aside else {
            return work();
        };
        let post = self.flights.post(Some(aside.wake.clone()));
        std::thread::scope(|scope| {
            let working = scope.spawn(move || {
                let _over = Over(post);
                work()
            });
            let mut rows = Vec::new();
            while !self.flights.drain(&mut rows) {
                let Heard::Event(event) = (aside.heard)(None) else {
                    continue;
                };
                let event = told(event, tools);
                let mut shown = Vec::new();
                self.note(&event, journal.as_deref_mut(), &mut shown);
                for command in engine.step(event) {
                    if let Command::Show(view) = command {
                        super::hosted(&view, tools);
                        shown.push(view);
                    } else {
                        self.held.push(command);
                    }
                }
                (aside.show)(shown);
            }
            match working.join() {
                Ok(done) => done,
                Err(why) => std::panic::resume_unwind(why),
            }
        })
    }

    /// The journal has the event before the engine does.
    pub(super) fn note(
        &self,
        event: &Event,
        journal: Option<&mut (dyn Journal + '_)>,
        shown: &mut Vec<View>,
    ) {
        if let Some(journal) = journal
            && let Err(why) = journal.applied(event)
        {
            // The journal is incomplete from here: its later intents fail,
            // so nothing runs that it would not show.
            shown.push(View::Notice {
                agent: AgentId::MAIN,
                text: format!("the session journal is incomplete: {why}"),
            });
        }
    }
}

/// `call` as `agent` asked for it: what the host finds about it, and what
/// its tool says of its effects. The one time the tool is asked (#1350).
pub(super) fn asked_of(agent: AgentId, call: Named, tools: &dyn Tools) -> Wanted {
    let Named {
        tool,
        kind,
        subject,
        args,
    } = call;
    let mut wanted = Wanted {
        net: tools.needs_network(agent, &tool, &subject),
        shows: tools.shows(agent, &tool, (&subject, &args)),
        commit: tools.plans(agent, &tool, &args).map(Box::new),
        wants: None,
        unread: false,
        tool,
        kind,
        subject,
        args,
    };
    if let Some(tool) = tools.find(&wanted.tool) {
        let said = tool.effects(agent, &wanted.asked(agent), tools.places());
        wanted.wants = Some(said.map(Box::new));
    }
    wanted
}

/// The one way an event's calls get their effects when they did not come
/// with them: what a prompt brings is named by the host, and its tools are
/// asked here, before the journal and the engine see it.
pub(super) fn told(mut event: Event, tools: &dyn Tools) -> Event {
    if let Event::Attach(attach) = &mut event {
        // What a prompt brings is read by the main agent, whose prompt it is.
        let named = std::mem::take(&mut attach.named).into_iter();
        let told = named.map(|call| asked_of(AgentId::MAIN, call, tools));
        attach.reads.extend(told);
    }
    event
}

#[cfg(test)]
mod tests;
