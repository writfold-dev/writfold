//! Signing in from inside a session (RFC harness-login): the loop's side of
//! the login box. The slow part (the browser flow, the device flow) runs on
//! a thread of its own and reports through a channel the loop polls, so
//! typing never waits on it. The file is written here, on the loop's
//! thread; the engine is told only the mode, as an `AuthChanged` event.
use super::{Live, Msg};
use crate::auth::{
    Source, browser, callback,
    credential::Credential,
    flow::{self, Failed, Hooks, Progress},
};
use crate::login::Task;
use crate::present::Present;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use writfold_harness::event::{AuthMode, Event};
use writfold_harness_view::{clock::Cause, slash::Command};

/// How long a browser or device sign-in waits for the operator.
const WAIT: Duration = Duration::from_secs(300);

enum Told {
    Progress(Progress),
    Done(Result<Credential, Failed>),
}

pub struct SignIn {
    source: Source,
    from: Receiver<Told>,
    to: Sender<Told>,
    cancel: Arc<AtomicBool>,
}

fn changed(live: &Live, mode: AuthMode) {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "a closed channel means the receiver has gone, and there is no one left to tell"
    )]
    let _ = live.to.send(Msg::Event(Event::AuthChanged { mode }));
}

impl SignIn {
    pub fn new(source: Source) -> Self {
        let (to, from) = channel();
        SignIn {
            source,
            from,
            to,
            cancel: Arc::default(),
        }
    }

    /// `/login`: open the box.
    pub fn open(&self, present: &mut Present) {
        let off = self.source.oauth().err();
        present.open_login(self.source.provider().name, off);
    }

    /// `/logout` and `/status`, answered under the prompt.
    pub fn command(&self, command: Command, present: &mut Present, live: &Live) {
        let text = match command {
            Command::Logout => match self.source.sign_out() {
                Ok(true) => {
                    changed(live, AuthMode::SignedOut);
                    "signed out: the stored credential is removed".to_owned()
                }
                Ok(false) => "no stored credential to remove".to_owned(),
                Err(why) => why,
            },
            _ => self.source.status(),
        };
        present.say(text);
    }

    /// The box asked for work.
    pub fn task(&mut self, task: Task, present: &mut Present, live: &Live) {
        match task {
            Task::Cancel => self.cancel.store(true, Ordering::Relaxed),
            Task::Key(key) => match self.source.sign_in_key(key.reveal()) {
                Ok(()) => {
                    changed(live, AuthMode::ApiKey);
                    present.login_done("signed in with an API key".to_owned());
                }
                Err(why) => present.login_done(why),
            },
            Task::Chatgpt { device } => self.start(device, present),
        }
    }

    fn start(&self, device: bool, present: &mut Present) {
        let config = match self.source.oauth() {
            Ok(config) => config,
            Err(why) => return present.login_done(why),
        };
        self.cancel.store(false, Ordering::Relaxed);
        let (to, cancel) = (self.to.clone(), self.cancel.clone());
        std::thread::spawn(move || {
            let told = to.clone();
            let mut say = move |progress| {
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "a closed channel means the receiver has gone, and there is no one left to tell"
                )]
                let _ = told.send(Told::Progress(progress));
            };
            let mut none = || None;
            let mut hooks = Hooks {
                say: &mut say,
                cancel: &cancel,
                open: &browser::open,
                timeout: WAIT,
                port: callback::PORT,
                poll: Duration::from_secs(5),
                paste: &mut none,
                now: crate::auth::now(),
            };
            let done = if device {
                flow::device(&config, &mut hooks)
            } else {
                flow::browser(&config, &mut hooks)
            };
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a closed channel means the receiver has gone, and there is no one left to tell"
            )]
            let _ = to.send(Told::Done(done));
        });
    }

    /// What the flow thread has said since the last look.
    pub fn poll(&mut self, present: &mut Present, live: &Live) {
        while let Ok(told) = self.from.try_recv() {
            present.clock.mark(Cause::Stream);
            match told {
                Told::Progress(progress) => present.login_progress(&progress),
                Told::Done(Err(why)) => present.login_done(why.to_string()),
                Told::Done(Ok(credential)) => match self.source.sign_in(&credential) {
                    Ok(()) => {
                        changed(live, AuthMode::Chatgpt);
                        present.login_done(self.source.status());
                    }
                    Err(why) => present.login_done(why),
                },
            }
        }
    }
}
