//! The model provider at the edge (#454): OpenAI's Responses API behind
//! the harness's one [`Model`] port. The engine never sees a network; it
//! sees steps: text, at most one complete call, usage, and the end of the
//! response or its failure. Another provider (Kimi, GLM) is another
//! adapter of this one trait, built from [`Endpoint`] and a wire module.
//!
//! The request is a function of what the engine released: the same events
//! give the same bytes (`store: false`, the whole conversation each time,
//! keys in a fixed order). Responses are journaled as the engine's own
//! events (text, call, usage, done or failed), and a resumed session
//! replays those and never asks again. The key comes from `OPENAI_API_KEY`,
//! else the credential `/login` stored (`auth`), resolved at every request,
//! and appears in no event, journal line or message.
//!
//! Retry admission is a decision with a stated law (`retry.rs`); its Lean
//! proof is filed as writfold-dev/writfold#541.
use crate::cancels::Cancels;
use crate::providers::reported::Reported;
use crate::providers::{self, key::Held};
use std::sync::Arc;
use writfold_harness::{
    event::{ModelChoice, Released},
    id::AgentId,
    port::{Flight, Landed, Model, ModelStep},
};

mod brief;
mod chosen;
mod digest;
mod endpoint;
mod history;
mod limits;
mod live;
mod noted;
pub mod pictures;
pub mod plan;
mod replayed;
mod reply;
mod retry;
mod sse;
mod stream;
mod tape;
mod tools;
mod transport;
pub mod withhold;

#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) use brief::ENV_MAX_LINES;
pub(crate) use brief::{Environment, environment_block};
pub use digest::{due_at, hard_at};
pub use endpoint::offered;
pub use limits::key_page;
pub use live::Sink;
#[cfg(test)]
pub(crate) use plan::levels;
pub use tape::Tape;
#[cfg(test)]
pub(crate) use tape::redact;
#[cfg(test)]
pub(crate) use tools::definitions as tool_definitions;
#[cfg(test)]
pub(crate) use transport::Limits;
pub use transport::{Endpoint, Secret};

/// OpenAI's flagship model as its models page names it, the one its
/// function-calling guide uses: a current default, replaced with `--model-id`.
pub const DEFAULT_MODEL: &str = "gpt-6.3-astra";

/// What the assembled request named. Choosing another model changes the
/// next request, not a reply still out or waiting beside a running tool.
pub(super) struct Sent {
    pub(super) model: String,
    pub(super) bare: bool,
    pub(super) plan: bool,
    pub(super) owner: Option<sha2::Sha256>,
    pub(super) prepared: pictures::Prepared,
    pub(super) last_fault: (Option<writfold_core::native::picture::Fault>, Option<u16>),
}

/// OpenAI over HTTPS, one blocking request per model step.
pub struct OpenAi {
    pub endpoint: Endpoint,
    pub model: String,
    /// How hard the model is asked to think; none leaves it to the model.
    pub effort: Option<String>,
    /// What each running child's requests name instead (`chosen`).
    pub(super) children: std::collections::BTreeMap<AgentId, ModelChoice>,
    pub(super) history: history::History,
    /// The row every conversation starts with (#846).
    brief: Option<String>,
    /// Compact per-grant brief parts for child agents (#1066).
    child_brief: Option<brief::ChildBrief>,
    pub(in crate::provider) listing: tools::Listing,
    cancels: Arc<Cancels>,
    pub(super) tape: Tape,
    /// The request assembled for an agent and not yet sent: the exact
    /// bytes the model-request site saw.
    pub(super) pending: std::collections::BTreeMap<AgentId, String>,
    /// Where a reply's words go as they arrive, for painting only.
    live: Option<Sink>,
    /// Where each response's counts are added (#883).
    record: Option<crate::usage::Record>,
    /// What the provider said of the models' own efforts.
    reported: Reported,
    pub(super) sent: std::collections::BTreeMap<AgentId, Sent>,
    /// Where the key comes from, asked before every request.
    source: Option<crate::auth::Source>,
    /// Requests use the operator's ChatGPT plan, as of the last one built.
    pub(super) plan: bool,
    /// What the operator is to be told with an agent's next reply: items
    /// stopped being sent.
    told: std::collections::BTreeMap<AgentId, String>,
    /// When each agent's last request was built, and how long after the
    /// one before it (#912).
    pub(super) asked: std::collections::BTreeMap<AgentId, (std::time::Instant, Option<u64>)>,
    /// Shared session picture store and state (#1592, #1593).
    pub(super) pictures: crate::pictures::Pictures,
}

impl OpenAi {
    /// Note in `reported` what responses say of the models' own efforts.
    pub fn set_reported(&mut self, reported: Reported) {
        self.reported = reported;
    }

    /// Paint a reply's words through `sink` as they arrive.
    pub fn set_live(&mut self, sink: Sink) {
        self.live = Some(sink);
    }

    /// From the environment, else the stored sign-in; a key is needed now.
    #[cfg(test)]
    pub fn from_env(model: Option<String>, tape: Tape) -> Result<Self, String> {
        let source = crate::auth::Source::standard(crate::auth::OPENAI, None);
        let choice = ModelChoice {
            id: model.unwrap_or_else(|| DEFAULT_MODEL.to_owned()),
            effort: None,
        };
        Self::from_source(choice, tape, source, true)
    }

    /// From `source` (the environment, else the stored sign-in) and
    /// `OPENAI_BASE_URL` (optional, for compatible endpoints). With a
    /// replayed `tape` no key is needed and none is read. `signed_in` asks
    /// for a key now (a one-turn run); an interactive session starts
    /// without one and says so at its first request.
    pub fn from_source(
        choice: ModelChoice,
        tape: Tape,
        source: crate::auth::Source,
        signed_in: bool,
    ) -> Result<Self, String> {
        let ModelChoice { id, effort } = choice;
        let model = providers::wire(&id);
        if tape.replaying() {
            let key = Held::at(Secret::new("replay".to_owned())?, &[]);
            let endpoint = Endpoint::with("replay".to_owned(), key);
            let mut made = Self::new(endpoint, model);
            made.tape = tape;
            made.effort = effort;
            return Ok(made);
        }
        let key = match source.resolve() {
            Ok(key) => key,
            Err(why) if signed_in => return Err(why),
            Err(_) => Secret::new("not-signed-in".to_owned())?,
        };
        let endpoint = endpoint::resolve(source.provider(), key, source.plan())?;
        let mut made = Self::new(endpoint, model);
        made.tape = tape;
        made.effort = effort;
        made.source = Some(source);
        Ok(made)
    }

    /// The key of the next request, from where it is kept: a sign-in made
    /// since the last one is used, one about to end is renewed.
    fn rekey(&mut self) -> Result<(), String> {
        let Some(source) = &self.source else {
            return Ok(());
        };
        let provider = source.provider();
        let secret = source.resolve()?;
        self.endpoint.key = Held::of(provider, secret, self.plan, Some(&self.endpoint.base));
        // A ChatGPT token is for OpenAI's API and is sent nowhere else.
        if self.plan && !self.endpoint.key.reaches(&self.endpoint.base) {
            return Err(format!(
                "a ChatGPT sign-in works only with {}: unset {}, or use an API key",
                provider.base, provider.base_var
            ));
        }
        Ok(())
    }

    pub fn new(endpoint: Endpoint, model: String) -> Self {
        let pictures = crate::pictures::Pictures::default();
        pictures.set_default_model(&model);
        OpenAi {
            endpoint,
            model,
            effort: None,
            children: std::collections::BTreeMap::new(),
            history: history::History::default(),
            brief: None,
            child_brief: None,
            listing: tools::Listing::default(),
            cancels: Arc::default(),
            tape: Tape::Off,
            pending: std::collections::BTreeMap::new(),
            live: None,
            record: None,
            reported: Reported::default(),
            sent: Default::default(),
            source: None,
            plan: false,
            told: std::collections::BTreeMap::new(),
            asked: std::collections::BTreeMap::new(),
            pictures,
        }
    }

    #[cfg(test)]
    pub(crate) fn set_tape(&mut self, tape: Tape) {
        self.tape = tape;
    }

    /// Stopping an agent here ends its request in flight within a fraction
    /// of a second, and no other agent's.
    pub fn canceller(&self) -> Arc<Cancels> {
        self.cancels.clone()
    }

    pub(super) fn brief_for(&self, agent: AgentId) -> Option<String> {
        if let (Some(acts), Some(cb)) = (self.listing.grants.get(&agent), &self.child_brief) {
            return cb.for_acts(acts);
        }
        self.brief.clone()
    }

    /// The request body for `agent`'s conversation as it stands.
    #[cfg(test)]
    pub fn body(&self, agent: AgentId) -> String {
        pictures::request_body(self, agent)
    }

    /// How the next request is paid for, read before its bytes are built.
    pub(super) fn settle_plan(&mut self) {
        self.plan = self
            .tape
            .planned()
            .unwrap_or_else(|| self.source.as_ref().is_some_and(crate::auth::Source::plan));
    }

    /// The model and route a reply belongs to. Summaries are synchronous.
    fn responding(&self, agent: AgentId) -> (&str, bool) {
        match self.sent.get(&agent) {
            Some(sent) => (&sent.model, sent.plan),
            None => (self.named(agent).0, self.plan),
        }
    }

    /// A plan offers some models and not others: say which, when a request
    /// failed over its model.
    fn over_model(&self, agent: AgentId, why: &str) -> Option<String> {
        let (model, plan) = self.responding(agent);
        if !plan || self.tape.replaying() || !why.contains("model") {
            return None;
        }
        let offered = plan::offered(&self.endpoint.catalog().ok()?);
        (!offered.is_empty() && !offered.iter().any(|one| one == model)).then(|| {
            let next = match agent {
                AgentId::MAIN => ": choose one with /model",
                _ => "",
            };
            format!("{why}; your plan offers {}{next}", offered.join(", "))
        })
    }

    fn failed(&self, agent: AgentId, text: String, why: &str) -> Vec<ModelStep> {
        let more = self.over_model(agent, why);
        let why = more.as_deref().unwrap_or(why);
        let mut steps = Vec::new();
        if !text.is_empty() {
            steps.push(ModelStep::Text(text));
        }
        steps.push(ModelStep::Failed(self.endpoint.key.secret().scrub(why)));
        steps
    }
}

/// The characters one conversation may hold: what a cut counts against.
const CONTEXT_CHARS: usize = 400_000;

impl Model for OpenAi {
    fn stage(&mut self, agent: AgentId, released: &[Released]) {
        self.history.release(agent, released);
    }

    fn cut(
        &mut self,
        agent: AgentId,
        keep: usize,
        owed: usize,
        summary: Option<&str>,
        inside: bool,
    ) -> writfold_harness::event::Cut {
        let room = CONTEXT_CHARS.saturating_sub(self.brief_for(agent).map_or(0, |s| s.len()));
        let tokens = crate::providers::models::image_tokens(self.named(agent).0);
        self.history
            .cut_with(agent, keep, (owed, room), summary, inside, tokens)
    }

    fn weigh(&mut self, agent: AgentId) -> Option<writfold_harness::event::Weight> {
        let context_room =
            CONTEXT_CHARS.saturating_sub(self.brief_for(agent).map_or(0, |s| s.len()));
        let model = self.named(agent).0;
        let tokens = crate::providers::models::image_tokens(model);
        let weight = self
            .history
            .weigh_in(agent, digest::room(model), Some(context_room), tokens);
        // Nothing was said yet, so there is nothing to drop.
        Some(weight.unwrap_or_default())
    }

    fn digest_request(&mut self, agent: AgentId, keep: usize, words: &str) -> Option<String> {
        Some(self.digest_body(agent, keep, words))
    }

    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }

    fn digest(&mut self, agent: AgentId, bytes: &str) -> writfold_harness::event::Digest {
        self.send_digest(agent, bytes)
    }

    fn choose(&mut self, agent: AgentId, choice: &ModelChoice) {
        self.keep(agent, choice);
        let wire = providers::wire(&choice.id);
        self.pictures.set_model(agent, &wire);
    }

    fn choice(&self) -> Option<ModelChoice> {
        Some(ModelChoice {
            id: self.model.clone(),
            effort: self.effort.clone(),
        })
    }

    fn allowance(&mut self, requests: u64) {
        self.listing.allowance = requests;
    }

    fn withhold(&mut self, tool: &str) {
        self.listing.withheld.push(tool.to_owned());
    }

    fn claims(&mut self, open: Arc<std::sync::atomic::AtomicBool>) {
        self.listing.goal = open;
    }

    fn tasks_on(&mut self, on: bool) {
        self.listing.tasks = on;
    }

    fn brief(&mut self, row: &str) {
        self.brief = Some(row.to_owned());
    }

    fn child_brief(&mut self, project: Option<&str>, skills: Option<&str>, spawns: Option<&str>) {
        self.child_brief = Some(brief::ChildBrief::from_parts(project, skills, spawns));
    }

    fn grants(&mut self, agent: AgentId, acts: &[writfold_core::native::authority::Act]) {
        if agent != AgentId::MAIN {
            self.listing.grants.insert(agent, acts.to_vec());
        }
    }

    fn recall(&mut self, agent: AgentId, past: writfold_harness::port::Past<'_>) {
        self.history.recall(agent, past);
    }

    fn assemble(&mut self, agent: AgentId, released: &[Released]) -> Option<String> {
        let body = pictures::build_request(self, agent, released);
        self.pending.insert(agent, body.clone());
        Some(body)
    }

    fn rewind(&mut self, agent: AgentId, passed: usize) -> bool {
        self.forget(agent);
        self.history.withhold.retried.remove(&agent);
        self.history.rewind(agent, passed)
    }

    fn forget(&mut self, agent: AgentId) {
        self.pending.remove(&agent);
        self.sent.remove(&agent);
    }

    fn next(&mut self, agent: AgentId, released: &[Released]) -> Vec<ModelStep> {
        match self.start(agent, released) {
            Flight::Here(steps) => steps,
            Flight::Away(perform) => self.land(agent, perform()),
        }
    }

    /// The request is built here, since the conversations are this
    /// adapter's; the post holds nothing of them, so the requests of several
    /// agents are out together (#526, #1837).
    fn start(&mut self, agent: AgentId, released: &[Released]) -> Flight {
        let body = pictures::take_request(self, agent, released);
        if let Some(why) = self
            .sent
            .get(&agent)
            .and_then(|sent| sent.prepared.journal_error.clone())
        {
            self.sent.remove(&agent);
            let steps = self.failed(agent, String::new(), &why);
            return Flight::Here(steps);
        }
        if let Err(why) = self.rekey() {
            if let Some(sent) = self.sent.remove(&agent) {
                let mut pics = self.history.pictures_mut(agent);
                let _ = pictures::settle_failed(
                    agent,
                    &sent.prepared,
                    writfold_core::native::picture::Fault::Unsent,
                    None,
                    &mut pics,
                    &self.pictures,
                );
            }
            let steps = self.failed(agent, String::new(), &why);
            return Flight::Here(steps);
        }
        let mut tap = live::Tap::new(self.live.clone(), agent);
        let flag = self.cancels.flag(agent);
        let wake = self.cancels.notify(agent);
        let (endpoint, tape) = (self.endpoint.clone(), self.tape.clone());
        Flight::Away(Box::new(move || {
            let got = transport::check_cancel(&flag)
                .map_err(transport::Lost::from)
                .and_then(|()| {
                    tape.post_notified(&endpoint, &body, &flag, Some(&wake), &mut |bytes| {
                        tap.bytes(bytes);
                    })
                });
            Landed::Wire(Box::new(got))
        }))
    }

    fn preview_wire(
        &self,
        agent: AgentId,
        wire: &(dyn std::any::Any + Send),
    ) -> Option<Vec<ModelStep>> {
        let got = wire.downcast_ref::<Result<transport::Got, transport::Lost>>()?;
        let Ok(got) = got else {
            return Some(Vec::new());
        };
        let (reader, cut) = reply::parse(got);
        let Ok(reply) = reader.finish(cut) else {
            return Some(Vec::new());
        };
        // A malformed response fails as a whole and runs no calls.
        Some(reply::calls(&reply, self.responding(agent).0).unwrap_or_default())
    }

    fn land(&mut self, agent: AgentId, landed: Landed) -> Vec<ModelStep> {
        let steps = match landed {
            Landed::Steps(steps) => steps,
            // The driver drops withdrawn tickets. A wire answer without
            // its request must never be credited to the current choice.
            Landed::Wire(_) if !self.sent.contains_key(&agent) => return Vec::new(),
            Landed::Wire(wire) => {
                let got = wire.downcast::<Result<transport::Got, transport::Lost>>();
                let lost = |_| Err("the request failed".to_owned().into());
                self.finish(agent, got.map_or_else(lost, |got| *got))
            }
        };
        self.sent.remove(&agent);
        steps
    }

    fn perform(&mut self, job: Box<dyn FnOnce() + Send>) {
        // Runs on Tokio's managed blocking pool, tracked in the runtime
        // supervisor JoinSet (zero ad-hoc OS thread spawns and zero Linux
        // comm thread-name inheritance, #1829, #1895).
        if !crate::runtime::spawn_blocking(job) {
            // A runtime that cannot start leaves the job dropped; the caller
            // sees no arrival and can stop cleanly.
        }
    }

    fn withdraw(&mut self, agent: AgentId) {
        self.history.withhold.retried.remove(&agent);
        if let Some(sent) = self.sent.remove(&agent) {
            let mut pics = self.history.pictures_mut(agent);
            let _ = pictures::settle_failed(
                agent,
                &sent.prepared,
                writfold_core::native::picture::Fault::Stopped,
                None,
                &mut pics,
                &self.pictures,
            );
        }
        self.cancels.withdraw(agent);
    }
}
