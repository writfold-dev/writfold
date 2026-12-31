//! Signing in from inside a session (RFC harness-login): the loop's side of
//! the `/login` screen. The slow parts, the browser flow and the check of a
//! sign-in, run on threads of their own and report through a channel the
//! loop polls, so typing never waits on them. The file is written here, on
//! the loop's thread; the engine is told only the mode, as an `AuthChanged`
//! event.
use super::{Live, Msg};
use crate::auth::{
    Source, browser, callback,
    check::{self, Checked},
    credential::Credential,
    flow::{self, Failed, Hooks, Progress},
    store::Check,
};
use crate::login::{Dialog, LeftWindow, Task, card};
use crate::present::Present;
use crate::provider::Secret;
use crate::providers::{PROVIDERS, Provider, key::Held};
use crate::wake::{Bell, Post};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use writfold_harness::event::{AuthMode, Event};
use writfold_harness_view::clock::Cause;

/// How long a browser sign-in waits for the operator.
const WAIT: Duration = Duration::from_secs(300);

struct CheckedOutcome {
    row: Provider,
    credential: Credential,
    base: String,
    checked: Checked,
    windows: Vec<LeftWindow>,
}

enum Told {
    Progress(Progress),
    Done(Result<Credential, Failed>),
    Checked(Box<CheckedOutcome>),
}

pub struct SignIn {
    source: Source,
    from: Receiver<(u64, Told)>,
    to: Post<(u64, Told)>,
    /// The attempt under way: what an earlier one says is not heard.
    attempt: u64,
    cancel: Arc<AtomicBool>,
    /// Where an address pasted into the screen goes: the flow under way.
    paste: Option<Sender<String>>,
    /// A sign-in that waits for the operator to say whether to keep it.
    unchecked: Option<(Provider, Credential, String)>,
}

fn row(id: &str) -> Option<Provider> {
    PROVIDERS.iter().find(|row| row.id == id).copied()
}

impl SignIn {
    /// The sign-in changed: the engine gets the mode, and the status box
    /// says whether requests now use the operator's plan.
    fn changed(&self, present: &mut Present, live: &Live, mode: AuthMode) {
        present.uses_plan(self.source.plan());
        present.signed_in_as(self.source.address());
        present.uses_key(self.source.keyed());
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a closed channel means the receiver has gone, and there is no one left to tell"
        )]
        let _ = live.to.send(Msg::Event(Event::AuthChanged { mode }));
    }

    pub fn new(source: Source, wake: &Bell) -> Self {
        let (to, from) = crate::wake::channel(wake);
        SignIn {
            source,
            from,
            to,
            attempt: 0,
            cancel: Arc::default(),
            paste: None,
            unchecked: None,
        }
    }

    fn cards(&self) -> Vec<card::Card> {
        let zone = crate::usage::day::zone(crate::auth::now());
        card::cards(&self.source, self.source.provider().id, zone)
    }

    /// `/login [provider]`: open the screen, on `provider`'s row when named (#1204).
    pub fn open(&self, provider: Option<&str>, present: &mut Present) {
        let cards = self.cards();
        match provider {
            None => present.open_login(Dialog::new(cards, String::new())),
            Some(id) => match Dialog::on_provider(cards, String::new(), id) {
                Some(dialog) => present.open_login(dialog),
                None => present.say(format!(
                    "no such provider: {id} · providers: {}",
                    PROVIDERS
                        .iter()
                        .map(|p| p.id)
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
            },
        }
    }

    /// Remove `id`'s sign-in, and no other's: what was done, in one line.
    fn sign_out(&self, id: &str, present: &mut Present, live: &Live) -> String {
        let Some(row) = row(id) else {
            return "no such provider".to_owned();
        };
        match self.source.of(row).sign_out() {
            Ok((had, said)) => {
                if had && row.id == self.source.provider().id {
                    self.changed(present, live, AuthMode::SignedOut);
                }
                said
            }
            Err(why) => why,
        }
    }

    /// `/logout [provider]`: with a provider, asks its sign-out confirmation
    /// directly on the `/login` screen (#1204); without one, signs out the
    /// session's provider under the prompt.
    pub fn command(&self, provider: Option<&str>, present: &mut Present, live: &Live) {
        let Some(id) = provider else {
            let said = self.sign_out(self.source.provider().id, present, live);
            present.say(said);
            return;
        };
        let Some(found) = row(id) else {
            present.say(format!(
                "no such provider: {id} · providers: {}",
                PROVIDERS
                    .iter()
                    .map(|p| p.id)
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
            return;
        };
        let target = self.source.of(found);
        if target.var(found.env).is_some() {
            present.say(format!(
                "set by {} in the environment; unset it there to sign out",
                found.env
            ));
            return;
        }
        if target.stored().is_none() {
            present.say(format!("{}: not signed in", found.name));
            return;
        }
        if let Some(dialog) = Dialog::sign_out_provider(self.cards(), String::new(), found.id) {
            present.open_login(dialog);
        }
    }

    /// The screen asked for work.
    pub fn task(&mut self, task: Task, present: &mut Present, live: &Live) {
        match task {
            Task::Cancel => {
                self.cancel.store(true, Ordering::Relaxed);
                self.attempt = self.attempt.saturating_add(1);
            }
            Task::Key {
                provider,
                base,
                key,
                plan,
            } => {
                let made = row(&provider)
                    .ok_or_else(|| "no such provider".to_owned())
                    .and_then(|row| Ok((row, Secret::new(key.reveal().trim().to_owned())?)));
                match made {
                    Ok((row, key)) => {
                        self.attempt = self.attempt.saturating_add(1);
                        let cred = Credential::api_key_at(key, Some(base.clone()), plan);
                        self.check(row, cred, base);
                    }
                    Err(why) => present.login_failed(why),
                }
            }
            Task::Browser(provider) => match row(&provider) {
                Some(row) => self.start(row, present),
                None => present.login_failed("no such provider".to_owned()),
            },
            Task::Pasted(text) => {
                let sent = self
                    .paste
                    .as_ref()
                    .is_some_and(|to| to.send(text.reveal().to_owned()).is_ok());
                if !sent {
                    present.login_failed("no sign-in is waiting; start one again".to_owned());
                }
            }
            Task::SignOut(provider) => {
                let said = self.sign_out(&provider, present, live);
                present.login_cards(self.cards());
                present.login_told(said);
            }
            Task::Keep(keep) => {
                let held = self.unchecked.take();
                if let Some((row, credential, base)) = held.filter(|_| keep) {
                    let silent = Checked::Silent("it would not list models".to_owned());
                    self.settle(
                        (row, &credential, &base),
                        &silent,
                        Vec::new(),
                        present,
                        live,
                    );
                }
            }
            // The presentation's own: they reach no loop.
            Task::Copy(_) | Task::Open(_) | Task::Models => {}
        }
    }

    /// Ask the provider about `credential`, on a thread; nothing is stored
    /// until it has not refused it. When the check succeeds and the provider
    /// supports remaining-quota queries, fetch its left windows (#1204).
    fn check(&self, row: Provider, credential: Credential, base: String) {
        let (to, attempt) = (self.to.clone(), self.attempt);
        let ask_enabled = {
            let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
            crate::standings::asks(home.as_deref(), &[])
        };
        crate::runtime::spawn_blocking(move || {
            let held = match &credential {
                Credential::ApiKey { key, .. } => Held::of(&row, key.clone(), false, Some(&base)),
                Credential::Chatgpt { access, .. } => {
                    Held::of(&row, access.clone(), true, Some(&base))
                }
            };
            let checked = check::check(&held, &base, check::PATIENCE, row.scope_codes);
            let windows = if matches!(checked, Checked::Models(_)) {
                let plan_key = credential.is_plan_key();
                match crate::usage::quota::fetch(&row, &held, &base, plan_key, ask_enabled) {
                    crate::usage::quota::QuotaOutcome::Stated { windows, .. } => {
                        let zone = crate::usage::day::zone(crate::auth::now());
                        crate::usage::quota::to_login_windows(&windows, zone)
                    }
                    crate::usage::quota::QuotaOutcome::Unavailable { .. } => Vec::new(),
                }
            } else {
                Vec::new()
            };
            let told = Told::Checked(Box::new(CheckedOutcome {
                row,
                credential,
                base,
                checked,
                windows,
            }));
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a closed channel means the receiver has gone, and there is no one left to tell"
            )]
            let _ = to.send((attempt, told));
        });
    }

    fn start(&mut self, row: Provider, present: &mut Present) {
        let source = self.source.of(row);
        let ready = (source.oauth()).and_then(|config| Ok((config, source.known()?)));
        let (config, known) = match ready {
            Ok(ready) => ready,
            Err(why) => return present.login_failed(why),
        };
        // A flag of its own: a flow that was cancelled stays cancelled.
        self.cancel = Arc::default();
        self.attempt = self.attempt.saturating_add(1);
        let (pasted, from_screen) = channel();
        self.paste = Some(pasted);
        let (to, cancel, attempt) = (self.to.clone(), self.cancel.clone(), self.attempt);
        crate::runtime::spawn_blocking(move || {
            let told = to.clone();
            let mut say = move |progress| {
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "a closed channel means the receiver has gone, and there is no one left to tell"
                )]
                let _ = told.send((attempt, Told::Progress(progress)));
            };
            let mut paste = || from_screen.try_recv().ok();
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
            let _ = to.send((attempt, Told::Done(done)));
        });
    }

    /// Store a sign-in the provider did not refuse, and say what came of it.
    fn settle(
        &self,
        (row, credential, base): (Provider, &Credential, &str),
        checked: &Checked,
        windows: Vec<LeftWindow>,
        present: &mut Present,
        live: &Live,
    ) {
        let source = self.source.of(row);
        let models = match checked {
            Checked::Refused(_) | Checked::Unsent(_) | Checked::Forbidden { .. } => {
                return present.login_checked_with(checked, base, Vec::new());
            }
            Checked::Models(models) => u64::try_from(models.len()).ok(),
            Checked::Silent(_) => None,
        };
        let stored = source.sign_in(credential).and_then(|()| {
            source.keep_check(Some(Check {
                at: crate::auth::now(),
                models,
                ended: false,
            }))
        });
        if let Err(why) = stored {
            return present.login_failed(why);
        }
        if row.id == self.source.provider().id {
            let mode = match credential {
                Credential::ApiKey { .. } => AuthMode::ApiKey,
                Credential::Chatgpt { .. } => AuthMode::Chatgpt,
            };
            self.changed(present, live, mode);
        }
        present.login_cards(self.cards());
        present.login_checked_with(checked, base, windows);
    }

    /// What the threads have said since the last look.
    pub fn poll(&mut self, present: &mut Present, live: &Live) {
        while let Ok((attempt, told)) = self.from.try_recv() {
            if attempt != self.attempt {
                continue;
            }
            present.clock.mark(Cause::Stream);
            match told {
                Told::Progress(progress) => present.login_progress(&progress),
                Told::Done(Err(why)) => {
                    let mut said = why.to_string();
                    if let Failed::NoPlan(client) = &why
                        && let Err(also) = self.source.keep_client(client)
                    {
                        said = also;
                    }
                    present.login_failed(said);
                }
                Told::Done(Ok(credential)) => {
                    let row = *self.source.provider();
                    let base = self.source.base();
                    present.login_checking(&base);
                    self.check(row, credential, base);
                }
                Told::Checked(outcome) => {
                    let CheckedOutcome {
                        row,
                        credential,
                        base,
                        checked,
                        windows,
                    } = *outcome;
                    if let Checked::Forbidden { .. } = checked {
                        present.login_checked_with(&checked, &base, Vec::new());
                        self.unchecked = Some((row, credential, base));
                    } else {
                        self.settle((row, &credential, &base), &checked, windows, present, live);
                    }
                }
            }
        }
    }
}
