//! Driven sitting inbox lifecycle (#1082): `opened N` / `closed N` framing,
//! admission through Core's proved `native::absent::takes`, and `Aside::heard`
//! integration.
use super::format::{self, RawLine, Record};
use super::watch::{Wake, next_sitting_number, prior_ids, recover_before_open, spawn_watcher};
use crate::cancels::Cancels;
use crate::journal::{
    self,
    fate::{Fate, Outcome},
    log::Log,
};
use crate::tools::run::stops::Stops;
use std::collections::BTreeSet;
use std::io;
use std::path::PathBuf;
use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, RecvTimeoutError, Sender as MpscSender},
};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use writfold_core::native::absent::{self, LineFound, SkipWhy, Taken};
use writfold_harness::{
    bus::Sender,
    drive::{Aside, Driver, Heard, Ports},
    engine::Engine,
    event::{Event, View},
    id::AgentId,
};

/// Pure admission decision for one inbox line, delegated directly to Core's
/// proved `native::absent::takes` (#1081, #1082).
pub fn admit_line(fits: bool, own: bool, inside: bool, seen: bool) -> Taken {
    absent::takes(fits, LineFound { own, inside, seen })
}

/// Active inbox reader owned by one driven sitting.
pub struct SittingInbox {
    path: PathBuf,
    sitting: u64,
    own: bool,
    seen: BTreeSet<String>,
    fated: BTreeSet<String>,
    log: Log,
    rx: Receiver<Wake>,
    tx: MpscSender<Wake>,
    stop_watcher: Arc<AtomicBool>,
    cursor: Arc<Mutex<(u64, usize)>>,
    watcher: Option<JoinHandle<()>>,
    stops: Arc<Stops>,
    cancels: Option<Arc<Cancels>>,
    deadline: Option<Instant>,
    timed_out: bool,
    started: Instant,
    closed: bool,
}

impl SittingInbox {
    /// Open the inbox for a driven sitting: append `opened N`, recover any
    /// unaccounted lines from earlier/killed sittings (`lapsed` or `bounced`),
    /// and start the watcher thread right after `opened N`.
    pub fn open(
        path: PathBuf,
        own: bool,
        read: Option<&journal::Read>,
        log: Log,
        stops: Arc<Stops>,
        cancels: Option<Arc<Cancels>>,
        seconds: Option<u64>,
    ) -> io::Result<Self> {
        let (taken_ids, mut fated_ids) = prior_ids(read);
        let mut seen: BTreeSet<String> = taken_ids.union(&fated_ids).cloned().collect();
        let sitting = next_sitting_number(&path)?;
        format::append_record(&path, &Record::Opened { sitting }).map_err(io::Error::other)?;
        let (start_offset, start_line) = recover_before_open(
            &path,
            sitting,
            own,
            (&taken_ids, &mut fated_ids, &mut seen),
            &log,
        )?;
        let (tx, rx) = mpsc::channel();
        let stop_watcher = Arc::new(AtomicBool::new(false));
        let cursor = Arc::new(Mutex::new((start_offset, start_line)));
        let deadline = seconds.map(|s| Instant::now() + Duration::from_secs(s));
        let watcher = spawn_watcher(
            path.clone(),
            Arc::clone(&cursor),
            Arc::clone(&stop_watcher),
            tx.clone(),
            deadline,
        )?;
        Ok(SittingInbox {
            path,
            sitting,
            own,
            seen,
            fated: fated_ids,
            log,
            rx,
            tx,
            stop_watcher,
            cursor,
            watcher: Some(watcher),
            stops,
            cancels,
            deadline,
            timed_out: false,
            started: Instant::now(),
            closed: false,
        })
    }

    /// Wake closure handed to `Driver`'s `Aside::wake` and signal handlers.
    pub fn wake_handle(&self) -> Arc<dyn Fn() + Send + Sync> {
        let tx = self.tx.clone();
        Arc::new(move || {
            let _ = tx.send(Wake::Driver);
        })
    }

    /// Elapsed milliseconds since sitting start for `Aside::now`.
    pub fn now_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// Run one driver step while hearing the inbox and applying live views.
    pub fn pump_step(
        &mut self,
        driver: &mut Driver,
        engine: &mut Engine,
        ports: &mut Ports<'_>,
        on_views: &mut impl FnMut(Vec<View>),
    ) -> Option<Vec<View>> {
        self.drain_into(driver);
        let wake = self.wake_handle();
        let started = self.started;
        let mut now = move || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let mut heard = |due: Option<u64>| self.heard(due);
        let mut aside = Aside {
            heard: &mut heard,
            show: on_views,
            wake,
            now: &mut now,
        };
        driver.pump_beside(engine, ports, Some(&mut aside))
    }

    /// Drain pending inbox lines and check `--seconds` between driver steps.
    pub fn drain_into(&mut self, driver: &mut Driver) {
        if self.check_timeout() {
            driver.interrupt(AgentId::MAIN);
        }
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Wake::Line(raw) => {
                    if let Some(event) = self.handle_raw(raw) {
                        match event {
                            Event::Interrupt { agent } => driver.interrupt(agent),
                            other => driver.push(other),
                        }
                    }
                }
                Wake::TimedOut => {
                    if !self.timed_out {
                        self.timed_out = true;
                        self.cancel_work();
                        driver.interrupt(AgentId::MAIN);
                    }
                }
                Wake::Driver => {}
            }
        }
    }

    /// Blocking wait for `Aside::heard` while a tool call or HTTP request is out.
    pub fn heard(&mut self, due: Option<u64>) -> Heard {
        if self.check_timeout() {
            return Heard::Event(Event::Interrupt {
                agent: AgentId::MAIN,
            });
        }
        let wait = self.next_wait(due);
        let msg = match wait {
            Some(dur) => self.rx.recv_timeout(dur),
            None => self.rx.recv().map_err(RecvTimeoutError::from),
        };
        match msg {
            Ok(Wake::Line(raw)) => match self.handle_raw(raw) {
                Some(event) => Heard::Event(event),
                None => Heard::Woken,
            },
            Ok(Wake::TimedOut) => {
                if !self.timed_out {
                    self.timed_out = true;
                    self.cancel_work();
                    Heard::Event(Event::Interrupt {
                        agent: AgentId::MAIN,
                    })
                } else {
                    Heard::Woken
                }
            }
            Ok(Wake::Driver) => Heard::Woken,
            Err(RecvTimeoutError::Timeout) => {
                if self.check_timeout() {
                    Heard::Event(Event::Interrupt {
                        agent: AgentId::MAIN,
                    })
                } else {
                    Heard::Due
                }
            }
            Err(RecvTimeoutError::Disconnected) => Heard::Yield,
        }
    }

    /// Close cleanly: join watcher, append `closed N`, and drain remaining
    /// unread lines up to `closed N` as `bounced`.
    pub fn close(&mut self) -> io::Result<()> {
        if self.closed {
            return Ok(());
        }
        self.closed = true;
        self.stop_and_join();
        format::append_record(
            &self.path,
            &Record::Closed {
                sitting: self.sitting,
            },
        )
        .map_err(io::Error::other)?;
        let mut buffered = Vec::new();
        while let Ok(msg) = self.rx.try_recv() {
            if let Wake::Line(raw) = msg {
                buffered.push(raw);
            }
        }
        for raw in buffered {
            self.bounce_at_close(raw);
        }
        let (mut offset, mut line_no) = *self.cursor.lock().unwrap_or_else(PoisonError::into_inner);
        for raw in format::read_from(&self.path, &mut offset, &mut line_no)? {
            if matches!(
                raw.parsed,
                Ok(Record::Closed { sitting }) if sitting == self.sitting
            ) {
                break;
            }
            self.bounce_at_close(raw);
        }
        Ok(())
    }

    fn bounce_at_close(&mut self, raw: RawLine) {
        match raw.parsed {
            Ok(Record::Mail { id, .. }) => {
                if admit_line(true, self.own, true, self.seen.contains(&id)) == Taken::Take {
                    self.seen.insert(id.clone());
                    self.fated.insert(id.clone());
                    let _ = self.log.fate(&Fate {
                        id,
                        outcome: Outcome::Bounced,
                        reason: Some("the turn ended first".to_owned()),
                    });
                }
            }
            Err(why) => {
                if admit_line(false, self.own, true, false) == Taken::Skip(SkipWhy::Unfit) {
                    let _ = self.log.fate(&Fate {
                        id: format!("inbox-line-{}", raw.number),
                        outcome: Outcome::Skipped,
                        reason: Some(why),
                    });
                }
            }
            Ok(Record::Opened { .. } | Record::Closed { .. } | Record::Stop { .. }) => {}
        }
    }

    fn handle_raw(&mut self, raw: RawLine) -> Option<Event> {
        match raw.parsed {
            Ok(Record::Opened { .. } | Record::Closed { .. }) => None,
            Ok(Record::Mail { id, to, text }) => {
                if admit_line(true, self.own, true, self.seen.contains(&id)) != Taken::Take {
                    return None;
                }
                self.seen.insert(id.clone());
                if to != "main" {
                    self.fated.insert(id.clone());
                    let _ = self.log.fate(&Fate {
                        id,
                        outcome: Outcome::Refused,
                        reason: Some(format!(
                            "address {to} is not supported yet (only main; see #919)"
                        )),
                    });
                    return None;
                }
                Some(Event::OperatorMail {
                    from: Sender::Program,
                    id: Some(id),
                    to: AgentId::MAIN,
                    text,
                })
            }
            Ok(Record::Stop { id }) => {
                if admit_line(true, self.own, true, self.seen.contains(&id)) != Taken::Take {
                    return None;
                }
                self.seen.insert(id);
                self.cancel_work();
                Some(Event::Interrupt {
                    agent: AgentId::MAIN,
                })
            }
            Err(why) => {
                if admit_line(false, self.own, true, false) == Taken::Skip(SkipWhy::Unfit) {
                    let _ = self.log.fate(&Fate {
                        id: format!("inbox-line-{}", raw.number),
                        outcome: Outcome::Skipped,
                        reason: Some(why),
                    });
                }
                None
            }
        }
    }

    fn cancel_work(&self) {
        self.stops.end();
        if let Some(cancels) = &self.cancels {
            cancels.end();
        }
    }

    fn check_timeout(&mut self) -> bool {
        if !self.timed_out
            && let Some(deadline) = self.deadline
            && Instant::now() >= deadline
        {
            self.timed_out = true;
            self.cancel_work();
            return true;
        }
        false
    }

    fn next_wait(&self, due: Option<u64>) -> Option<Duration> {
        let engine_wait = due.map(|at| Duration::from_millis(at.saturating_sub(self.now_ms())));
        let wall_wait = if self.timed_out {
            None
        } else {
            self.deadline
                .map(|at| at.saturating_duration_since(Instant::now()))
        };
        match (engine_wait, wall_wait) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        }
    }

    fn stop_and_join(&mut self) {
        self.stop_watcher.store(true, Ordering::SeqCst);
        if let Some(handle) = self.watcher.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for SittingInbox {
    fn drop(&mut self) {
        self.stop_and_join();
    }
}
