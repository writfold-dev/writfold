//! Signing in from inside a session (RFC harness-login): the loop's side of
//! the login box. The slow part (the browser flow) runs on a thread of its own and reports through a channel the loop polls, so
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

/// How long a browser sign-in waits for the operator.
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
    /// Where an address pasted into the box goes: the flow under way.
    paste: Option<Sender<String>>,
}

impl SignIn {
    /// The sign-in changed: the engine gets the mode, and the status box
    /// says whether requests now use the operator's plan.
    fn changed(&self, present: &mut Present, live: &Live, mode: AuthMode) {
        present.uses_plan(self.source.plan());
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a closed channel means the receiver has gone, and there is no one left to tell"
        )]
        let _ = live.to.send(Msg::Event(Event::AuthChanged { mode }));
    }

    pub fn new(source: Source) -> Self {
        let (to, from) = channel();
        SignIn {
            source,
            from,
            to,
            cancel: Arc::default(),
            paste: None,
        }
    }

    /// `/login`: open the box.
    pub fn open(&self, present: &mut Present) {
        present.open_login(self.source.provider().name);
    }

    /// `/logout` and `/status`, answered under the prompt.
    pub fn command(&self, command: Command, present: &mut Present, live: &Live) {
        let text = match command {
            Command::Logout => match self.source.sign_out() {
                Ok((had, said)) => {
                    if had {
                        self.changed(present, live, AuthMode::SignedOut);
                    }
                    said
                }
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
                    self.changed(present, live, AuthMode::ApiKey);
                    present.login_done("signed in with an API key".to_owned());
                }
                Err(why) => present.login_done(why),
            },
            Task::Chatgpt => self.start(present),
            Task::Pasted(text) => {
                let sent = self
                    .paste
                    .as_ref()
                    .is_some_and(|to| to.send(text.reveal().to_owned()).is_ok());
                if !sent {
                    present.login_done("no sign-in is waiting; /login to start one".to_owned());
                }
            }
        }
    }

    fn start(&mut self, present: &mut Present) {
        let ready = (self.source.oauth()).and_then(|config| Ok((config, self.source.known()?)));
        let (config, known) = match ready {
            Ok(ready) => ready,
            Err(why) => return present.login_done(why),
        };
        // A flag of its own: a flow that was cancelled stays cancelled.
        self.cancel = Arc::default();
        let (pasted, from_box) = channel();
        self.paste = Some(pasted);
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
            let mut paste = || from_box.try_recv().ok();
            let mut hooks = Hooks {
                say: &mut say,
                cancel: &cancel,
                open: &browser::open,
                timeout: WAIT,
                port: callback::PORT,
                paste: &mut paste,
                now: crate::auth::now(),
            };
            let done = flow::browser(&config, &known, &mut hooks);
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
                // The box is closed already, and may be open for another try.
                Told::Done(Err(Failed::Cancelled)) => {}
                Told::Done(Err(why)) => {
                    let mut said = why.to_string();
                    if let Failed::NoPlan(client) = &why
                        && let Err(also) = self.source.keep_client(client)
                    {
                        said = also;
                    }
                    present.login_done(said);
                }
                Told::Done(Ok(credential)) => match self.source.sign_in(&credential) {
                    Ok(()) => {
                        self.changed(present, live, AuthMode::Chatgpt);
                        present.login_done(self.source.status());
                    }
                    Err(why) => present.login_done(why),
                },
            }
        }
    }
}
