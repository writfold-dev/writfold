//! Hearing the operator while a request or a call is out (#871, #872). The
//! work runs on a thread of its own; this one goes on applying the events
//! that need neither the model nor a tool, and the rows of a call as they
//! are printed. The engine sees one event at a time, in the order the
//! journal holds, so a replay is the same session.
use super::{Driver, Ports};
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
        (engine, journal): (&mut Engine, Option<&mut (dyn Journal + '_)>),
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
                    self.apart(event, engine, journal.as_deref_mut(), aside);
                }
                if over {
                    break;
                }
                if let Some(event) = (aside.heard)(BEAT) {
                    self.apart(event, engine, journal.as_deref_mut(), aside);
                }
            }
            match working.join() {
                Ok(done) => done,
                Err(why) => std::panic::resume_unwind(why),
            }
        })
    }

    /// Apply one event now. A command that is more than something to show
    /// waits for the work to end.
    fn apart(
        &mut self,
        event: Event,
        engine: &mut Engine,
        journal: Option<&mut (dyn Journal + '_)>,
        aside: &mut Aside<'_>,
    ) {
        let mut shown = Vec::new();
        self.note(&event, journal, &mut shown);
        for command in engine.step(event) {
            if let Command::Show(view) = command {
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
        let work = |rows: &mpsc::Sender<Event>| {
            crate::tool::perform(tool, call, allowed, &mut |chunk| {
                let event = Event::ToolOutput {
                    call: call.id,
                    chunk: chunk.to_owned(),
                };
                // The other end is held until the call has returned.
                rows.send(event).ok();
            })
        };
        self.beside(work, (engine, ports.journal.as_deref_mut()), aside)
    }
}

#[cfg(test)]
mod tests;
