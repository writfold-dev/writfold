//! The goal on the worker's side (#1600): the operator's box and `/goal`
//! arrive here, and what happened is written to the journal and shown.
//! Approved with no turn running it starts one, whose prompt is the
//! operator's; approved in a turn it holds that turn and adds none.
use super::{Msg, hear::hear};
use crate::{
    cancels::Cancels,
    goal::{Happened, How, Shared},
    journal::log::Log,
};
use std::collections::VecDeque;
use std::sync::mpsc::Sender;
use writfold_harness::{
    drive::Driver,
    engine::Engine,
    event::{Command, Event, View},
    id::AgentId,
    question::Choice,
};
use writfold_harness_view::goal::{OPEN, PROMPT, Stated};

/// What the operator said of the goal.
pub enum Op {
    Set(Stated),
    End(How),
}

/// The goal as the worker holds it between the loop and the engine.
pub(super) struct Held {
    pub goal: Shared,
    /// The session's journal: what is shown of the goal is on it first.
    log: Log,
    /// The main agent's turn runs.
    pub running: bool,
    /// Rows that wait for the call or the turn's end they follow.
    waiting: Vec<View>,
}

impl Held {
    pub fn new(goal: Shared, log: Log) -> Self {
        Held {
            goal,
            log,
            running: false,
            waiting: Vec::new(),
        }
    }

    /// What the session opens with: its first views, and the goal's row when
    /// a resumed one still holds it. Nothing is started.
    pub fn opening(&self, first: Vec<Command>) -> Vec<View> {
        let resumed = self.goal.open().map(|stated| View::Injected {
            agent: AgentId::MAIN,
            source: OPEN.to_owned(),
            text: stated.encode(),
        });
        let shown = first.into_iter().filter_map(|command| match command {
            Command::Show(view) => Some(view),
            _ => None,
        });
        shown.chain(resumed).collect()
    }

    /// Hear `msg` between two steps of the loop.
    pub fn hear(
        &self,
        msg: Msg,
        seen: &Sender<Vec<View>>,
        (driver, cancel, later): (&mut Driver, &Cancels, &mut VecDeque<Msg>),
    ) {
        if let Some(msg) = self.heard(msg, seen) {
            hear(msg, driver, cancel, later);
        }
    }

    /// Take `msg` here when it speaks of the goal while a turn runs, else
    /// give it back.
    pub fn heard(&self, msg: Msg, seen: &Sender<Vec<View>>) -> Option<Msg> {
        match msg {
            Msg::Goal(op) if self.running => {
                take(op, (&self.goal, &self.log), seen, true);
                None
            }
            msg => Some(msg),
        }
    }

    /// A claim's box belongs to its goal: once the goal has ended, the box
    /// is closed unanswered, and the turn goes on.
    pub fn outlived(&self, engine: &Engine, driver: &mut Driver) {
        if let Some(request) = engine.claiming().filter(|_| self.goal.open().is_none()) {
            driver.push(Event::OperatorChose {
                request,
                choice: Choice::Dismissed,
            });
        }
    }

    /// Between turns: take it, and start the turn an approval starts.
    pub fn between(
        &self,
        op: Op,
        cancel: &Cancels,
        (driver, seen): (&mut Driver, &Sender<Vec<View>>),
    ) {
        cancel.settle(AgentId::MAIN);
        let Some(happened) = take(op, (&self.goal, &self.log), seen, false) else {
            return;
        };
        if let Happened::Set { stated, .. } = happened {
            driver.push(Event::Prompt {
                agent: AgentId::MAIN,
                text: format!("{PROMPT}{}", stated.shown()),
            });
        }
    }

    /// Write and show what the policy did: its rows stand after the call
    /// that did it, or before the turn's end.
    pub fn follow(&mut self, views: &mut Vec<View>) {
        for happened in self.goal.happened() {
            let lost = write(&self.log, &happened);
            self.waiting.push(happened.view());
            self.waiting.extend(lost);
        }
        self.running |= (views.iter())
            .any(|view| matches!(view, View::Prompt { agent, .. } if *agent == AgentId::MAIN));
        let ended = (views.iter()).position(
            |view| matches!(view, View::TurnEnded { agent, .. } if *agent == AgentId::MAIN),
        );
        let called = (views.iter()).any(|view| matches!(view, View::CallFinished { .. }));
        if let Some(at) = ended {
            self.running = false;
            let rest = views.split_off(at);
            views.append(&mut self.waiting);
            views.extend(rest);
        } else if called {
            views.append(&mut self.waiting);
        }
    }
}

/// Take it: it is on the disk, then its row is shown, so nothing that was
/// shown is lost to a kill; where the journal takes no line, a row after it
/// says so. `running`: a turn is.
fn take(
    op: Op,
    (goal, log): (&Shared, &Log),
    seen: &Sender<Vec<View>>,
    running: bool,
) -> Option<Happened> {
    let happened = match op {
        Op::Set(stated) => goal.set(stated, !running),
        Op::End(how) => goal.end(how),
    }?;
    let lost = write(log, &happened);
    drop(seen.send([happened.view()].into_iter().chain(lost).collect()));
    Some(happened)
}

/// Write it; the row that says it was not written, when it was not.
fn write(log: &Log, happened: &Happened) -> Option<View> {
    let why = log.goal(happened).err()?;
    Some(View::Notice {
        agent: AgentId::MAIN,
        text: format!(
            "the session journal is incomplete: {why}: what was just said of the goal is not \
             recorded and will not hold after a resume"
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::FileJournal;

    #[test]
    fn a_goal_the_journal_does_not_take_is_said_to_be_unrecorded()
    -> Result<(), Box<dyn std::error::Error>> {
        let journal = FileJournal::full()?;
        let goal = Shared::default();
        goal.restore(Some(Stated::default()));
        let (seen, shown) = std::sync::mpsc::channel();
        take(Op::End(How::Dropped), (&goal, &journal.log()), &seen, false);
        let views = shown.try_recv()?;
        let said = matches!(views.last(), Some(View::Notice { text, .. })
            if text.contains("not recorded") && text.contains("after a resume"));
        assert!(said && views.len() == 2, "{views:?}");
        Ok(())
    }
}
