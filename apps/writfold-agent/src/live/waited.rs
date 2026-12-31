//! How a quiet worker waits: the next thing the operator sends or the
//! engine's nearest deadline, and the word that the session is up.
use super::*;
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

/// Sleep until something is sent or the engine's nearest deadline, and give
/// the driver the time it is then.
pub(super) fn quiet(
    waiting: &mut Waiting,
    from: &Receiver<Msg>,
    policy: (&mut CorePolicy, &Cancels),
    (clock, driver, engine): (&Clock, &mut Driver, &Engine),
) -> Next {
    let sleep = clock.until(engine.expires_at());
    let next = waited(waiting, (from, sleep), policy);
    clock.beat(driver, engine);
    next
}

/// What a quiet worker does next.
pub(super) enum Next {
    Event(Event),
    Report(ReportRequest),
    Work(String),
    Undo(Option<u64>),
    Goal(goal::Op),
    Tick,
    Over,
}

/// The next thing the operator sent, or a tick when the engine's nearest
/// deadline comes first. With none it sleeps until something is sent.
fn waited(
    waiting: &mut Waiting,
    (from, sleep): (&Receiver<Msg>, Option<Duration>),
    (policy, cancel): (&mut CorePolicy, &Cancels),
) -> Next {
    let hear = || match sleep {
        Some(left) => from.recv_timeout(left),
        None => from.recv().map_err(RecvTimeoutError::from),
    };
    match waiting.later.pop_front().map_or_else(hear, Ok) {
        Ok(Msg::Event(event)) => {
            if let Event::Prompt { agent, .. } | Event::Interrupt { agent } = &event {
                cancel.settle(*agent);
            }
            Next::Event(event)
        }
        Ok(Msg::Load(id)) => Next::Event(loads::load(policy, id)),
        Ok(Msg::Settle(unsure)) => Next::Event(policy.settle_asked(&unsure)),
        Ok(Msg::Report(asked)) => Next::Report(asked),
        Ok(Msg::Work(words)) => Next::Work(words),
        Ok(Msg::Undo(id)) => Next::Undo(id),
        Ok(Msg::Goal(op)) => Next::Goal(op),
        Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => Next::Over,
        // The skills are loaded at the loop's top, before their prompt.
        Ok(Msg::Named(skills)) => {
            waiting.named.extend(skills);
            Next::Tick
        }
        // Left over from a step that has returned.
        Ok(Msg::Wake) | Err(RecvTimeoutError::Timeout) => Next::Tick,
    }
}

/// The session is up; the loop is told once, with nothing to show.
pub(super) fn is_up(up: &AtomicBool, seen: &Post<Vec<View>>) {
    if !up.swap(true, Ordering::SeqCst) {
        // A loop that has gone needs no word.
        seen.send(Vec::new()).ok();
    }
}
