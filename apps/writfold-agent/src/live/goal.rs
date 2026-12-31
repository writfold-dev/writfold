//! The goal on the worker's side (#1600, #1602, #1603, #1652): the
//! operator's box and `/goal` arrive here, and what happened is written to
//! the journal, stepped into the engine, and shown.
use super::{Clock, Msg, hear};
use crate::{
    cancels::Cancels,
    goal::{Happened, How, Shared},
    journal::log::Log,
    wake::Post,
};
use writfold_core::native::goal::{Event as GoalEvent, Who};
use writfold_harness::{
    drive::Driver,
    engine::Engine,
    event::{Command, Event, View},
    id::AgentId,
    question::Choice,
};
use writfold_harness_view::goal::{Check, LEFT, OPEN, PROMPT, Stated};
use writfold_kb::plan::goal_check::id_hash;

/// What the operator said of the goal.
pub enum Op {
    Set(Stated),
    More(u64),
    End(How),
}

fn check_hash(stated: &Stated) -> Option<u64> {
    match stated.effective_check() {
        Check::Words => None,
        Check::Command(cmd) => Some(id_hash(&cmd)),
        Check::Gate(id) => Some(id_hash(&format!("gate:{id}"))),
        Check::Gates => Some(id_hash("gates")),
        Check::Plan => Some(id_hash("plan")),
    }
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
        let left = self
            .goal
            .granted_and_left()
            .map(|(_, left)| View::Injected {
                agent: AgentId::MAIN,
                source: LEFT.to_owned(),
                text: left.to_string(),
            });
        let shown = first.into_iter().filter_map(|command| match command {
            Command::Show(view) => Some(view),
            _ => None,
        });
        shown.chain(resumed).chain(left).collect()
    }

    /// Persist and publish any decrease/change in the open goal's remaining
    /// request count so a crash mid-turn never forgets spent requests and the
    /// status meter stays exact (#1602).
    pub fn sync_left(&self, engine: &Engine, views: &mut Vec<View>) {
        self.goal
            .set_handed_over(writfold_harness::engine::has_handed_over_turn(engine));
        let Some(left) = engine.goal_left() else {
            return;
        };
        if self
            .goal
            .granted_and_left()
            .is_some_and(|(_, prev)| prev == left)
        {
            return;
        }
        self.goal.settle_left(left);
        if let Some(lost) = write(&self.log, &Happened::Left(left)) {
            views.push(lost);
        }
        views.push(View::Injected {
            agent: AgentId::MAIN,
            source: LEFT.to_owned(),
            text: left.to_string(),
        });
    }

    /// Take `msg` here when it speaks of the goal while a turn runs, else
    /// give it back.
    pub fn heard(&self, msg: Msg, seen: &Post<Vec<View>>) -> Option<Msg> {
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
    pub fn outlived(&self, engine: &Engine, driver: &mut Driver, clock: Clock) {
        if let Some(request) = engine.claiming().filter(|_| self.goal.open().is_none()) {
            let event = Event::OperatorChose {
                request,
                choice: Choice::Dismissed,
            };
            hear::push(event, driver, clock);
        }
    }

    /// Between turns: take it, step it into the engine, and start a turn when
    /// approving a goal or adding requests via `/goal more`.
    pub fn between(
        &self,
        op: Op,
        cancel: &Cancels,
        (driver, seen): (&mut Driver, &Post<Vec<View>>),
    ) {
        cancel.settle(AgentId::MAIN);
        let Some(happened) = take(op, (&self.goal, &self.log), seen, false) else {
            return;
        };
        match happened {
            Happened::Set { stated, .. } => {
                driver.push(Event::Goal {
                    who: Who::Operator,
                    event: GoalEvent::Set {
                        check: check_hash(&stated),
                        requests: stated.granted(),
                        stops: stated.stop_bound(),
                    },
                });
                driver.push(Event::Prompt {
                    agent: AgentId::MAIN,
                    text: format!("{PROMPT}{}", stated.shown()),
                    blocks: Vec::new(),
                });
            }
            Happened::More(n) => {
                driver.push(Event::Goal {
                    who: Who::Operator,
                    event: GoalEvent::More(n),
                });
                if let Some(stated) = self.goal.open() {
                    driver.push(Event::Prompt {
                        agent: AgentId::MAIN,
                        text: format!("Continue working toward the goal: {}", stated.shown()),
                        blocks: Vec::new(),
                    });
                }
            }
            Happened::Ended(how) => {
                let reached = !matches!(how, How::Dropped);
                driver.push(Event::Goal {
                    who: Who::Operator,
                    event: GoalEvent::Finish { reached },
                });
            }
            Happened::Left(_) => {}
        }
    }

    /// Write and show what the policy did: its rows stand after the call
    /// that did it, or before the turn's end.
    pub fn follow(&mut self, views: &mut Vec<View>) {
        for happened in self.goal.happened() {
            let lost = write(&self.log, &happened);
            self.waiting.extend(happened.view());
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
    seen: &Post<Vec<View>>,
    running: bool,
) -> Option<Happened> {
    let happened = match op {
        Op::Set(stated) => goal.set(stated, !running),
        Op::More(n) => goal.more(n),
        Op::End(how) => goal.end(how),
    }?;
    let lost = write(log, &happened);
    drop(seen.send(happened.view().into_iter().chain(lost).collect()));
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
        let (seen, shown) = crate::wake::channel(&Default::default());
        take(Op::End(How::Dropped), (&goal, &journal.log()), &seen, false);
        let views = shown.try_recv()?;
        let said = matches!(views.last(), Some(View::Notice { text, .. })
            if text.contains("not recorded") && text.contains("after a resume"));
        assert!(said && views.len() == 2, "{views:?}");
        Ok(())
    }
}
