//! Hearing the operator while a request or a call is out (#871, #872). The
//! work runs on a thread of its own; this one goes on applying the events
//! that need neither the model nor a tool, and the rows of a call as they
//! are printed. The engine sees one event at a time, in the order the
//! journal holds, so a replay is the same session.
use super::{Driver, Ports};
use crate::event::{Named, Wanted};
use crate::id::AgentId;
use crate::port::Tools;
use crate::{
    engine::Engine,
    event::{Command, Event, View},
    port::Journal,
    tool::{Allowed, Call, Outcome, Tool},
};
use std::{sync::mpsc, time::Duration};

/// How long one wait for the operator lasts: the most a finished request is
/// noticed late.
const BEAT: Duration = Duration::from_millis(5);

/// What the edge gives and takes while work is out.
pub struct Aside<'a> {
    /// The next event that may be applied now, waiting at most this long.
    pub heard: &'a mut dyn FnMut(Duration) -> Option<Event>,
    pub show: &'a mut dyn FnMut(Vec<View>),
}

impl Driver {
    /// Do `work`, hearing the operator meanwhile when there is an edge.
    pub(super) fn beside<T: Send>(
        &mut self,
        work: impl FnOnce(&mpsc::Sender<Event>) -> T + Send,
        (engine, journal, tools): (&mut Engine, Option<&mut (dyn Journal + '_)>, &dyn Tools),
        aside: Option<&mut Aside<'_>>,
    ) -> T {
        let (rows, printed) = mpsc::channel();
        let Some(aside) = aside else {
            let done = work(&rows);
            drop(rows);
            self.queue.extend(printed);
            return done;
        };
        let mut journal = journal;
        std::thread::scope(|scope| {
            let working = scope.spawn(move || work(&rows));
            loop {
                // Asked before the last look at the rows: none is missed.
                let over = working.is_finished();
                while let Ok(event) = printed.try_recv() {
                    self.apart(
                        told(event, tools),
                        (engine, journal.as_deref_mut(), tools),
                        aside,
                    );
                }
                if over {
                    break;
                }
                if let Some(event) = (aside.heard)(BEAT) {
                    self.apart(
                        told(event, tools),
                        (engine, journal.as_deref_mut(), tools),
                        aside,
                    );
                }
            }
            match working.join() {
                Ok(done) => done,
                Err(why) => std::panic::resume_unwind(why),
            }
        })
    }

    /// Apply one event now. A command that is more than something to show
    /// waits for the work to end; what a view tells the host is told now.
    fn apart(
        &mut self,
        event: Event,
        (engine, journal, tools): (&mut Engine, Option<&mut (dyn Journal + '_)>, &dyn Tools),
        aside: &mut Aside<'_>,
    ) {
        let mut shown = Vec::new();
        self.note(&event, journal, &mut shown);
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
                agent: crate::id::AgentId::MAIN,
                text: format!("the session journal is incomplete: {why}"),
            });
        }
    }

    /// Run one call, its rows shown as they come.
    pub(super) fn ran(
        &mut self,
        (tool, call, allowed): (&dyn Tool, &Call, &Allowed),
        engine: &mut Engine,
        ports: &mut Ports<'_>,
        aside: Option<&mut Aside<'_>>,
    ) -> Outcome {
        let tools = ports.tools;
        let places = tools.places();
        let work = move |rows: &mpsc::Sender<Event>| {
            let mut row = |chunk: &str| {
                let event = Event::ToolOutput {
                    call: call.id,
                    chunk: chunk.to_owned(),
                };
                // The other end is held until the call has returned.
                rows.send(event).ok();
            };
            tools.ready(&mut row);
            crate::tool::perform(tool, call, (allowed, places), &mut row)
        };
        let kept = (engine, ports.journal.as_deref_mut(), ports.tools);
        self.beside(work, kept, aside)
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
