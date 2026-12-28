//! The models `/model` lists (#848). On the operator's ChatGPT plan they
//! are the account's own catalogue, asked for once when the list first
//! opens, on a thread of its own, so typing never waits on it; it is the
//! one list that asks the network. With an API key they are the provider's
//! table, and nothing is asked. The operator's own `[model] ids` follow.
use super::Live;
use crate::{auth::Source, present::Present, provider, wake::channel};
use std::sync::mpsc::{Receiver, TryRecvError};
use writfold_harness::event::{Event, ModelChoice};
use writfold_harness_view::clock::Cause;
use writfold_harness_view::scene::Scene;

type Answer = Result<Vec<String>, String>;

enum State {
    Unread,
    Reading(Receiver<Answer>),
    Read,
    /// Asked again the next time the list opens.
    Failed,
}

pub struct Catalogue {
    source: Source,
    ids: Vec<String>,
    state: State,
    /// Whether the rows are a plan's: another sign-in reads them again.
    plan: bool,
    /// Where the lists of what subagents may use are.
    files: crate::child_models::Files,
}

const KEYS: &str = "enter chooses · ctrl+s subagents · esc closes";

impl Catalogue {
    pub fn new(source: Source, ids: Vec<String>, at: &crate::session::Where) -> Self {
        Catalogue {
            source,
            ids,
            state: State::Unread,
            plan: false,
            files: crate::child_models::Files::of(at),
        }
    }

    fn show(&self, present: &mut Present, header: String, found: Vec<String>, whole: bool) {
        let mut all = found;
        for id in &self.ids {
            if !all.contains(id) {
                all.push(id.clone());
            }
        }
        present.offer(
            header,
            all.iter().map(|id| crate::providers::models::known(id)),
            whole,
        );
        self.mark(present);
        present.clock.mark(Cause::Stream);
    }

    fn mark(&self, present: &mut Present) {
        let marks = self.files.marks();
        for why in &marks.unread {
            present.say(why.clone());
        }
        present.marked(marks);
    }

    /// Allow or disallow `id` in the operator's file, and tell the session.
    pub fn allow(&self, present: &mut Present, (id, on): (&str, bool), scene: &Scene, live: &Live) {
        match self.files.allow(id, on) {
            Ok(()) => {
                let session = scene.model.clone();
                let session = session.unwrap_or_else(|| present.models.used.clone());
                let told = self.files.told(session).0;
                super::play::send(live, Event::Children(Box::new(told)));
            }
            Err(why) => present.say(format!("not changed: {why}")),
        }
        self.mark(present);
        present.clock.mark(Cause::Input);
    }

    /// Read the models when the list is open and they are not read yet.
    pub fn poll(&mut self, present: &mut Present) {
        let open = present.choosing_model();
        if present.on_plan() != self.plan {
            (self.plan, self.state) = (present.on_plan(), State::Unread);
        }
        match &self.state {
            State::Unread if open && self.plan => {
                self.show(
                    present,
                    "reading the models your plan offers…".into(),
                    Vec::new(),
                    false,
                );
                let (to, from) = channel(&present.wake);
                let source = self.source.clone();
                let own = present.reported.clone();
                writfold_runtime::threads::spawn(move || {
                    #[expect(
                        clippy::let_underscore_must_use,
                        reason = "a closed channel means the session has gone, and there is no one left to tell"
                    )]
                    let _ = to.send(provider::offered(&source, &own));
                });
                self.state = State::Reading(from);
            }
            State::Unread if open => {
                let ids = crate::providers::models::ids();
                self.show(present, format!("models · {KEYS}"), ids, false);
                self.state = State::Read;
            }
            State::Reading(from) => {
                let answer = match from.try_recv() {
                    Ok(answer) => answer,
                    Err(TryRecvError::Empty) => return,
                    Err(TryRecvError::Disconnected) => Err("the reader stopped".to_owned()),
                };
                match answer {
                    Ok(found) => {
                        let header = format!("models your plan offers · {KEYS}");
                        self.show(present, header, found, true);
                        self.state = State::Read;
                    }
                    Err(why) => {
                        let header = format!("your plan's models could not be read: {why}");
                        self.show(present, header, Vec::new(), false);
                        self.state = State::Failed;
                    }
                }
            }
            State::Failed if !open => self.state = State::Unread,
            State::Unread | State::Read | State::Failed => {}
        }
    }
}

/// A choice as the journal holds it: its name in full.
pub(super) fn model_event(mut choice: ModelChoice) -> Event {
    choice.id = crate::providers::full(&choice.id);
    Event::Model(choice)
}
