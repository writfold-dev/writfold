//! What the terminal draws of the background tasks (#989): the engine's
//! state in words, and what only the host knows of a process.
use crate::tools::CoreTools;
use std::sync::mpsc::Sender;
use writfold_core::native::task::{How, State, Stopper};
use writfold_harness::{
    engine::{Engine, tasks::Held},
    event::{TaskLine, View},
};

fn agent(number: u64) -> String {
    match number {
        0 => "main".to_owned(),
        _ => format!("agent {number}"),
    }
}

/// How an ended task ended, in words that need no colour.
fn ended(held: &Held) -> Option<(bool, String)> {
    let State::Ended(how) = held.task.state else {
        return None;
    };
    let words = match how {
        How::Exit { code, .. } => return Some((code == 0, format!("exit {code}"))),
        // Somebody meant it: no failure.
        How::Stopped(Stopper::Operator) => return Some((true, "stopped by you".to_owned())),
        How::Stopped(Stopper::Agent(by)) => {
            return Some((true, format!("stopped by {}", agent(by))));
        }
        How::OwnerEnded => format!("ended with {}", agent(held.task.owner)),
        How::SessionEnded => "ended with the session".to_owned(),
        How::Limit => format!("stopped at the {} hour limit", held.life_s / 3600),
        How::Lost => "lost".to_owned(),
        How::NotStarted => "not started".to_owned(),
    };
    Some((false, words))
}

/// The rows of this sitting's tasks: a task of an earlier one has none.
pub(super) fn lines(engine: &Engine, set: &CoreTools) -> Vec<TaskLine> {
    (engine.tasks().iter())
        .filter(|held| !held.gone)
        .map(|held| {
            let seen = set.tasks.seen(held.task.id);
            let (mut age_s, mut lines, last) = seen.unwrap_or_default();
            let ended = ended(held);
            if ended.is_some() {
                // Its age stopped when it did.
                (age_s, lines) = held.took.unwrap_or((age_s, lines));
            }
            TaskLine {
                id: held.task.id,
                command: held.command.clone(),
                ended,
                // Whole minutes: an idle session is not repainted each second.
                age_s: age_s - age_s % 60,
                lines,
                last,
            }
        })
        .collect()
}

/// What was last said, so that only a change is said.
#[derive(Default)]
pub(super) struct Rows(Vec<TaskLine>, Option<u32>);

impl Rows {
    pub(super) fn say(&mut self, engine: &Engine, set: &CoreTools, seen: &Sender<Vec<View>>) {
        let now = Rows(lines(engine, set), engine.wakes_spent());
        if now.0 == self.0 && now.1 == self.1 {
            return;
        }
        let (rows, unwoken) = (now.0.clone(), now.1);
        *self = now;
        // A closed terminal hears nothing.
        drop(seen.send(vec![View::Tasks { rows, unwoken }]));
    }
}
