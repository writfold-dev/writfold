//! The goal on the worker's side (#1600): the operator's box and `/goal`
//! arrive here, and what happened is written to the journal and shown.
//! Approved with no turn running it starts one, whose prompt is the
//! operator's; approved in a turn it holds that turn and adds none.
use crate::{
    goal::{Happened, How, Shared},
    journal::FileJournal,
};
use std::sync::mpsc::Sender;
use writfold_harness::{drive::Driver, event::Event, event::View, id::AgentId};
use writfold_harness_view::goal::{PROMPT, Stated};

/// What the operator said of the goal.
pub enum Op {
    Set(Stated),
    End(How),
}

/// Take it: the row is shown now. `running`: a turn is.
pub(super) fn take(
    op: Op,
    goal: &Shared,
    seen: &Sender<Vec<View>>,
    running: bool,
) -> Option<Happened> {
    let happened = match op {
        Op::Set(stated) => goal.set(stated, !running),
        Op::End(how) => goal.end(how),
    }?;
    drop(seen.send(vec![happened.view()]));
    Some(happened)
}

/// Between turns: take it, write it, and start the turn an approval starts.
pub(super) fn between(
    op: Op,
    (goal, file): (&Shared, &mut FileJournal),
    (driver, seen): (&mut Driver, &Sender<Vec<View>>),
) {
    let Some(happened) = take(op, goal, seen, false) else {
        return;
    };
    write(file, &happened);
    if let Happened::Set { stated, .. } = happened {
        driver.push(Event::Prompt {
            agent: AgentId::MAIN,
            text: format!("{PROMPT}{}", stated.shown()),
        });
    }
}

#[expect(
    clippy::let_underscore_must_use,
    reason = "the journal keeps its own failure and refuses what follows it"
)]
fn write(file: &mut FileJournal, happened: &Happened) {
    let _ = file.goal(happened);
}

/// Write what was shown at once, and show and write what the policy did:
/// its rows stand after the call that did it, or before the turn's end.
pub(super) fn follow(
    views: &mut Vec<View>,
    waiting: &mut Vec<View>,
    goal: &Shared,
    file: &mut FileJournal,
) {
    for happened in goal.unwritten() {
        write(file, &happened);
    }
    let ended = (views.iter())
        .position(|view| matches!(view, View::TurnEnded { agent, .. } if *agent == AgentId::MAIN));
    let called = (views.iter()).any(|view| matches!(view, View::CallFinished { .. }));
    let mut fresh = Vec::new();
    for happened in goal.happened() {
        write(file, &happened);
        fresh.push(happened.view());
    }
    waiting.append(&mut fresh);
    if let Some(at) = ended {
        let rest = views.split_off(at);
        views.append(waiting);
        views.extend(rest);
    } else if called {
        views.append(waiting);
    }
}
