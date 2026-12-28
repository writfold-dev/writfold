//! What the operator's files say of reports, and which drafts `held` posts
//! without a box (#892): those this session made that no earlier look saw.
use super::{Reports, What};
use crate::{
    folder_told,
    live::Live,
    session::Where,
    standings,
    wake::{Bell, channel},
};
use std::collections::BTreeSet;
use std::os::fd::OwnedFd;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use writfold_core::native::approval::Standing;
use writfold_core::native::report::State;
use writfold_kb::report::{self, Record};

/// The standing of `report`, the deny list and the tracker.
#[derive(Clone, Debug)]
pub struct Rules {
    pub standing: Standing,
    pub said: standings::Reports,
}

impl Rules {
    /// The rules of a session, read once at its start. A list or a file that
    /// cannot be read is an error, and the session does not start: there is
    /// no default to fall back on that could not post what the operator's
    /// own file would have held back.
    pub fn read(standing: Standing, home: Option<&Path>) -> Result<Self, String> {
        Ok(Rules {
            standing,
            said: standings::reports(home)?,
        })
    }
}

/// The drafts under `held`, looked for on a thread of their own.
pub(super) struct Held {
    pub(super) rules: Rules,
    /// Asks for a look, and what the looks found; none unless drafts are
    /// posted without a box. The thread ends when its asker is dropped.
    looks: Option<(
        Sender<()>,
        Receiver<String>,
        writfold_runtime::threads::JoinGuard,
    )>,
    /// Says that a draft was made, by whatever process; it is followed until
    /// the pipe's end is dropped.
    made: Option<(
        OwnedFd,
        Option<writfold_runtime::threads::JoinGuard>,
        Receiver<()>,
    )>,
}

/// Whether `record` is a draft `session` made.
fn made_by(record: &Record, session: &str) -> bool {
    record.state == State::Draft
        && (record.seen.first()).is_some_and(|seen| seen.session.as_deref() == Some(session))
}

/// The drafts `session` made that are not in `seen`, each once.
fn fresh(drafts: &report::Drafts, seen: &mut BTreeSet<String>, session: &str) -> Vec<String> {
    let mut fresh = Vec::new();
    for record in drafts.all() {
        if !seen.contains(&record.id) {
            if made_by(&record, session) {
                fresh.push(record.id.clone());
            }
            seen.insert(record.id);
        }
    }
    fresh
}

impl Held {
    pub(super) fn new(at: &Where, rules: Rules, wake: &Bell) -> Self {
        let drafts = (rules.standing == Standing::Held)
            .then(|| report::drafts_at(&at.kb, &at.cwd).ok())
            .flatten();
        // Followed before the first look: a draft made between is told.
        let made = drafts.as_ref().and_then(|drafts| {
            let (stopped, stop) = rustix::pipe::pipe().ok()?;
            let (post, made) = channel(wake);
            let guard = folder_told::follow(&drafts.folder(), stopped, post)
                .map(writfold_runtime::threads::JoinGuard::new);
            Some((stop, guard, made))
        });
        let looks = drafts.map(|drafts| {
            // What is there as the session starts is none that it made.
            let mut seen: BTreeSet<String> =
                (drafts.all().into_iter()).map(|record| record.id).collect();
            let (ask, asked) = mpsc::channel::<()>();
            let (post, found) = channel(wake);
            let session = at.session.clone();
            let worker = std::thread::spawn(move || {
                while asked.recv().is_ok() {
                    // Every question so far has the one answer.
                    while asked.try_recv().is_ok() {}
                    for id in fresh(&drafts, &mut seen, &session) {
                        if post.send(id).is_err() {
                            return;
                        }
                    }
                }
            });
            (
                ask,
                found,
                writfold_runtime::threads::JoinGuard::new(worker),
            )
        });
        Held { rules, looks, made }
    }
}

impl Reports {
    /// Ask for what `held` posts. The drafts are looked for when the session
    /// has said something and no turn runs, and when one was made
    /// while none runs: another process may make one for this session.
    pub(super) fn held(&mut self, live: &Live, (busy, came): (bool, bool)) {
        let Some((ask, found, _)) = &self.held.looks else {
            return;
        };
        let made =
            (self.held.made.as_ref()).is_some_and(|(_, _, made)| made.try_iter().count() > 0);
        if (came || made) && !busy {
            // A thread that is gone looks for nothing.
            ask.send(()).ok();
        }
        let found: Vec<String> = found.try_iter().collect();
        for id in found {
            self.ask(live, What::Held { id });
        }
    }
}

#[cfg(test)]
mod tests;
