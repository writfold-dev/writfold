//! How a quiet worker waits: the engine's clock, the next thing the operator
//! sends, and the word that the session is up.
use super::*;

/// The engine's time: it goes on from the last time of the journal, so that
/// a wait asked for after a resume is as long as it says (#1828).
pub(super) struct Clock {
    began: Instant,
    from_ms: u64,
}

impl Clock {
    pub(super) fn from(from_ms: u64) -> Self {
        Clock {
            began: Instant::now(),
            from_ms,
        }
    }

    fn now(&self) -> u64 {
        let ran = u64::try_from(self.began.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.from_ms.saturating_add(ran)
    }

    /// How long until `at`; none when nothing is due.
    fn until(&self, at: Option<u64>) -> Option<Duration> {
        at.map(|at| Duration::from_millis(at.saturating_sub(self.now())))
    }
}

impl Clock {
    /// Give the driver the time as it is.
    pub(super) fn beat(&self, driver: &mut Driver, engine: &Engine) {
        driver.beat(self.now(), engine);
    }
}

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

/// The session does not start, and why; nobody may be left to hear it.
pub(super) fn refused(ready: &Sender<Started>, why: String) -> io::Result<Option<Ended>> {
    ready.send(Err(why)).ok();
    Ok(None)
}

/// What a quiet worker does next.
pub(super) enum Next {
    Event(Event),
    Report(Asked),
    Work(String),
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
        Ok(Msg::Goal(op)) => Next::Goal(op),
        Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => Next::Over,
        // The skills are loaded at the loop's top, before their prompt.
        Ok(Msg::Named(skills)) => {
            waiting.named.extend(skills);
            Next::Tick
        }
        Err(RecvTimeoutError::Timeout) => Next::Tick,
    }
}

/// The session is up; the loop is told once, with nothing to show.
pub(super) fn is_up(up: &AtomicBool, seen: &Post<Vec<View>>) {
    if !up.swap(true, Ordering::SeqCst) {
        // A loop that has gone needs no word.
        seen.send(Vec::new()).ok();
    }
}
