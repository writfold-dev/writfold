//! The sessions `/resume` lists (#849): the journal folder, read each time
//! the list opens, on a thread of its own, so typing never waits on it.
use crate::{present::Present, sessions::Folder, wake::channel};
use std::sync::mpsc::{Receiver, TryRecvError};
use writfold_harness_view::{
    clock::Cause,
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
                writfold_runtime::threads::spawn(move || {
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
