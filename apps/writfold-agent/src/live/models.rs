//! The models `/model` lists (#848). On the operator's ChatGPT plan they
//! are the account's own catalogue, asked for once when the list first
//! opens, on a thread of its own, so typing never waits on it; it is the
//! one list that asks the network. With an API key they are the provider's
//! table, and nothing is asked. The operator's own `[model] ids` follow.
use crate::{auth::Source, present::Present, provider};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use writfold_harness_view::clock::Cause;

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
}

const KEYS: &str = "enter chooses · esc closes";

impl Catalogue {
    pub fn new(source: Source, ids: Vec<String>) -> Self {
        Catalogue {
            source,
            ids,
            state: State::Unread,
            plan: false,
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
            all.iter().map(|id| provider::models::known(id)),
            whole,
        );
        present.clock.mark(Cause::Stream);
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
                let (to, from) = channel();
                let source = self.source.clone();
                std::thread::spawn(move || {
                    #[expect(
                        clippy::let_underscore_must_use,
                        reason = "a closed channel means the session has gone, and there is no one left to tell"
                    )]
                    let _ = to.send(provider::offered(&source));
                });
                self.state = State::Reading(from);
            }
            State::Unread if open => {
                let ids = provider::models::ids();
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
