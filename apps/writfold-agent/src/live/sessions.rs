//! The sessions `/resume` lists (#849): the journal folder, read each time
//! the list opens, on a thread of its own, so typing never waits on it.
use crate::{
    present::Present,
    sessions::Folder,
    wake::{Bell, channel},
};
use std::sync::mpsc::{Receiver, TryRecvError};
use writfold_harness_view::{
    clock::Cause,
    scene::Scene,
    sessions::{Session, Sessions},
};

enum State {
    /// The list is not open.
    Shut,
    Reading(Receiver<(Vec<Session>, usize)>),
    Read,
}

pub struct Earlier {
    pub folder: Folder,
    /// The session in use, which is not listed.
    own: String,
    state: State,
    /// Pending off-thread `/resume ID` journal check (#1069).
    checking: Option<Receiver<Result<(String, String), String>>>,
}

/// The line over the rows.
fn header(shown: usize, older: usize) -> String {
    let what = match (shown, older) {
        (0, 0) => return "no earlier session in this work tree · esc closes".to_owned(),
        (_, 0) => "sessions of this work tree".to_owned(),
        (_, older) => format!("sessions of this work tree · {older} older not listed"),
    };
    format!("{what} · enter resumes · esc closes")
}

impl Earlier {
    pub fn new(folder: Folder, own: String) -> Self {
        Earlier {
            folder,
            own,
            state: State::Shut,
            checking: None,
        }
    }

    /// Check `/resume ID` on a worker thread so the key loop never reads disk (#1069).
    pub fn check_resume(&mut self, id: String, wake: &Bell) {
        let (to, from) = channel(wake);
        let folder = self.folder.clone();
        crate::runtime::spawn_blocking(move || {
            let outcome = folder.check(&id).map(|run| (id, run));
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a closed channel means the session was left, and there is no one left to tell"
            )]
            let _ = to.send(outcome);
        });
        self.checking = Some(from);
    }

    /// Poll a pending off-thread `/resume ID` check.
    pub fn poll_resume(
        &mut self,
        present: &mut Present,
        scene: &Scene,
        busy: bool,
    ) -> Option<super::play::Opening> {
        let from = self.checking.as_ref()?;
        let outcome = match from.try_recv() {
            Ok(outcome) => outcome,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => {
                self.checking = None;
                return None;
            }
        };
        self.checking = None;
        if scene.starting {
            present.say("the session is still starting; try again in a moment".to_owned());
            return None;
        }
        if busy || !scene.asks.is_empty() {
            present.say("a turn is running: press esc to stop it, then try again".to_owned());
            return None;
        }
        match outcome {
            Ok((session, run)) => {
                let model = scene.model.as_ref().unwrap_or(&present.models.used);
                Some(super::play::Opening {
                    confirm: false,
                    session,
                    run: Some(run),
                    model: model.clone(),
                })
            }
            Err(why) => {
                present.say(why);
                None
            }
        }
    }

    fn show(present: &mut Present, header: String, all: Vec<Session>) {
        present.sessions = Sessions { header, all };
        present.clock.mark(Cause::Stream);
    }

    /// Read the folder when the list opens.
    pub fn poll(&mut self, present: &mut Present) {
        if !present.choosing_session() {
            self.state = State::Shut;
            return;
        }
        match &self.state {
            State::Shut => {
                let reading = "reading the sessions of this work tree…";
                Self::show(present, reading.to_owned(), Vec::new());
                let (to, from) = channel(&present.wake);
                let (folder, own) = (self.folder.clone(), self.own.clone());
                crate::runtime::spawn_blocking(move || {
                    #[expect(
                        clippy::let_underscore_must_use,
                        reason = "a closed channel means the list was closed, and there is no one left to tell"
                    )]
                    let _ = to.send(folder.list(&own));
                });
                self.state = State::Reading(from);
            }
            State::Reading(from) => {
                let (all, older) = match from.try_recv() {
                    Ok(found) => found,
                    Err(TryRecvError::Empty) => return,
                    Err(TryRecvError::Disconnected) => (Vec::new(), 0),
                };
                Self::show(present, header(all.len(), older), all);
                self.state = State::Read;
            }
            State::Read => {}
        }
    }
}
