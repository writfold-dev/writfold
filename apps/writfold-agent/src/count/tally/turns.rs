//! The main agent's turns (#1586): where each starts and ends is what the
//! engine does with the journal's events, not the number of prompts, since a
//! prompt taken while a turn runs opens none.
use super::{Line, Read, Tally};
use writfold_core::guard::Decision;
use writfold_harness::{
    engine::Engine,
    event::{Command, Cut, Event, View},
    id::AgentId,
    site::Site,
};

/// The last word the journal has of how a turn ended.
#[derive(Clone, Copy)]
enum End {
    Unrecorded,
    Answered,
    Interrupted,
    Failed,
}

struct Turn {
    said: End,
    /// The engine ended it.
    ended: bool,
    /// The journal's line says it had no request left (#1581).
    line: bool,
    /// The engine, replaying it, ran out: for a journal without the line.
    spent: bool,
    /// It was answered with its last request, in a sitting from before the
    /// line: whether it was cut is not said.
    last: bool,
}

impl Turn {
    const NEW: Turn = Turn {
        said: End::Unrecorded,
        ended: false,
        line: false,
        spent: false,
        last: false,
    };
}

pub fn count(tally: &mut Tally, read: &Read) {
    let (fresh, _) = Engine::new();
    let mut engine = fresh.with_digest(crate::digest::of);
    let mut turns: Vec<Turn> = Vec::new();
    let mut size = None;
    // The sitting is from before a turn without requests had its line.
    let mut old = false;
    for (at, row) in read.rows.iter().enumerate() {
        let event = match row {
            Line::Applied(event) => event,
            // It stands after the event that ended the turn.
            Line::OutOfRequests(_) => {
                if let Some(turn) = turns.last_mut() {
                    turn.line = true;
                }
                continue;
            }
            _ => continue,
        };
        if matches!(event, Event::Configure(_)) {
            old = read.unnumbered.contains(&at);
        }
        note(tally, event, &mut size);
        let commands = engine.step(event.clone());
        for command in &commands {
            let Command::Show(view) = command else {
                continue;
            };
            let open = turns.last_mut().filter(|turn| !turn.ended);
            match view {
                View::Prompt { agent, .. } if *agent == AgentId::MAIN && open.is_none() => {
                    turns.push(Turn::NEW);
                }
                View::OutOfRequests(_) => {
                    if let Some(turn) = turns.last_mut() {
                        turn.spent = true;
                    }
                }
                View::TurnEnded { agent, .. } if *agent == AgentId::MAIN => {
                    // The word of the event that ended it comes first.
                    if let Some(turn) = open {
                        said(turn, event);
                        turn.ended = true;
                        turn.last = old && engine.requests_left() == 0;
                    }
                }
                _ => {}
            }
        }
        if let Some(turn) = turns.last_mut().filter(|turn| !turn.ended) {
            said(turn, event);
        }
    }
    for turn in turns {
        add(tally, &turn);
    }
}

/// What `event` says of how the main turn ends.
fn said(turn: &mut Turn, event: &Event) {
    turn.said = match event {
        Event::ModelDone { agent } if *agent == AgentId::MAIN => End::Answered,
        Event::Interrupt { agent } if *agent == AgentId::MAIN => End::Interrupted,
        Event::ModelFailed { agent, .. } if *agent == AgentId::MAIN => End::Failed,
        _ => return,
    };
}

/// What a turn's events count besides its end.
fn note(tally: &mut Tally, event: &Event, size: &mut Option<u64>) {
    match event {
        Event::ModelUsage { agent, used, .. } if *agent == AgentId::MAIN => *size = used.input,
        Event::Verdict {
            site: Site::Stop,
            verdict,
            ..
        } if verdict.decision == Decision::Deny => {
            tally.held_back = tally.held_back.saturating_add(1);
        }
        Event::Cut {
            cut: Cut::Done { dropped, kept, .. },
            ..
        } => tally.cuts.push((*dropped, *kept, *size)),
        _ => {}
    }
}

fn add(tally: &mut Tally, turn: &Turn) {
    tally.turns = tally.turns.saturating_add(1);
    let cell = match (turn.line, turn.spent, turn.said) {
        (true, _, _) => &mut tally.out_of_requests,
        // It asked for one request more than it had: no answer.
        (false, true, _) => &mut tally.out_of_requests,
        (false, false, End::Answered) if turn.last => &mut tally.at_allowance,
        (false, _, _) if !turn.ended => &mut tally.unrecorded,
        (false, _, End::Answered) => &mut tally.answered,
        (false, _, End::Interrupted) => &mut tally.interrupted,
        (false, _, End::Failed) => &mut tally.failed,
        (false, _, End::Unrecorded) => &mut tally.unrecorded,
    };
    *cell = cell.saturating_add(1);
}
