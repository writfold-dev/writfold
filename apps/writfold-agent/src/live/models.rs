//! The models `/model` lists (#848, #1124): one group per signed-in provider
//! with what is left on the right, and unsigned providers as one row at the
//! end (`Enter` opens `/login`). On the operator's ChatGPT plan, OpenAI's
//! rows are the account's own catalogue, asked for once when the list first
//! opens, on a thread of its own, so typing never waits on it. With an API
//! key they are the provider's table, and nothing is asked. The operator's
//! own `[model] ids` follow under their provider.
use super::Live;
use crate::{auth::Source, present::Present, provider, providers, wake::channel};
use std::sync::mpsc::{Receiver, TryRecvError};
use writfold_harness::event::{Event, ModelChoice};
use writfold_harness_view::clock::Cause;
use writfold_harness_view::models::{Known, ProviderGroup};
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
    /// Last OpenAI catalogue fetched so quota refreshes can rebuild headings.
    openai_found: Vec<String>,
    openai_whole: bool,
    header: String,
    /// Last quota answer counter reflected in the headings.
    quota_gen: u64,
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
            openai_found: Vec::new(),
            openai_whole: false,
            header: format!("models · {KEYS}"),
            quota_gen: 0,
            files: crate::child_models::Files::of(at),
        }
    }

    fn sign_in_label(target: &Source, row: &providers::Provider) -> String {
        if target.var(row.env).is_some() {
            return format!("API key ({})", row.env);
        }
        if target.plan() {
            return "ChatGPT plan".to_owned();
        }
        if target.is_plan_key() {
            return row
                .sign_ins
                .iter()
                .find(|w| w.plan_key)
                .map_or("plan", |w| w.name)
                .to_owned();
        }
        "API key".to_owned()
    }

    fn left_label(present: &Present, row: &providers::Provider) -> Option<String> {
        let now = (present.now)();
        let zone = crate::usage::day::known_zone();
        if row.id == providers::OPENAI.id {
            let s = crate::present::codex_standing(present, now, zone)?;
            return Some(format!("{} {}% left", s.label, s.left));
        }
        let s = present.providers.quotas.standing(row.id, now, zone)?;
        Some(format!("{} {}% left", s.label, s.left))
    }

    fn group_models(&self, row: &providers::Provider, found: &[String], whole: bool) -> Vec<Known> {
        let mut ids = if row.id == providers::OPENAI.id && (!found.is_empty() || whole) {
            found.to_vec()
        } else {
            providers::models::ids_for(row.id)
        };
        for custom in &self.ids {
            if providers::for_model(None, custom).id == row.id {
                let wire = providers::wire(custom);
                if !ids.contains(&wire) {
                    ids.push(wire);
                }
            }
        }
        ids.into_iter()
            .map(|id| providers::models::known_for(row.id, &id))
            .collect()
    }

    fn partition_providers(
        &self,
        session_prov: &str,
    ) -> (Vec<(providers::Provider, Source)>, Vec<providers::Provider>) {
        let mut signed = Vec::new();
        let mut unsigned = Vec::new();
        for row in providers::PROVIDERS {
            let target = self.source.of(*row);
            if target.signed_out() && row.id != session_prov {
                unsigned.push(*row);
            } else {
                signed.push((*row, target));
            }
        }
        if let Some(pos) = signed.iter().position(|(r, _)| r.id == session_prov) {
            let first = signed.remove(pos);
            signed.insert(0, first);
        }
        (signed, unsigned)
    }

    fn show(&mut self, present: &mut Present, header: String, found: Vec<String>, whole: bool) {
        self.header = header.clone();
        self.openai_found = found.clone();
        self.openai_whole = whole;
        self.quota_gen = present.providers.quotas.answers();
        let session_prov = providers::for_model(None, &present.models.used.id).id;
        let (signed, unsigned) = self.partition_providers(session_prov);
        let mut groups = Vec::new();
        let mut all: Vec<Known> = Vec::new();
        for (row, target) in &signed {
            groups.push(ProviderGroup {
                id: row.id.to_owned(),
                name: row.name.to_owned(),
                signed_in: true,
                sign_in: Self::sign_in_label(target, row),
                left: Self::left_label(present, row),
            });
            all.extend(self.group_models(row, &found, whole));
        }
        for row in unsigned {
            groups.push(ProviderGroup {
                id: row.id.to_owned(),
                name: row.name.to_owned(),
                signed_in: false,
                sign_in: String::new(),
                left: None,
            });
        }
        crate::present::offer_grouped(present, header, groups, all.into_iter(), whole);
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
        if open
            && matches!(self.state, State::Read)
            && present.providers.quotas.answers() != self.quota_gen
        {
            let header = self.header.clone();
            let found = self.openai_found.clone();
            let whole = self.openai_whole;
            self.show(present, header, found, whole);
            return;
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
                crate::runtime::spawn_blocking(move || {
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
