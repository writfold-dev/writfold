//! What the engine cannot do itself. The edge implements it: a provider
//! client, Core's policy in process, tool adapters and the journal.
//! The mocks in [`crate::mock`] implement them with canned answers.
use crate::{
    event::{Event, Released, Wanted},
    id::AgentId,
    site::{Site, Verdict},
    tool::{Call, Kind, Outcome, Tool},
};

/// One thing a model produced.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ModelStep {
    Text(String),
    Call {
        tool: String,
        kind: Kind,
        subject: String,
        args: String,
    },
    /// Tokens the provider reported for this response. Order does not
    /// matter: it is accounting, not a turn input.
    Usage(crate::event::Used),
    /// The limits this response stated; before its [`ModelStep::Usage`].
    Stated(Box<crate::event::Stated>),
    /// The response failed or ended early. No call from it is run; the turn
    /// is interrupted, never settled.
    Failed(String),
    Done,
    /// The response's output items, to be journaled with it (#912).
    Items {
        items: Vec<String>,
        mark: String,
    },
    /// Kept items are not sent again, and why.
    Dropped(String),
    /// Nothing was answered: the kept items were refused and are gone.
    /// The request is built again, asked of the site again and sent.
    Again(String),
}

/// One thing that passed between the engine and a model in an earlier
/// process, as the journal tells it.
#[derive(Clone, Copy, Debug)]
pub enum Past<'a> {
    /// What a request carried to the model.
    Released(&'a [Released]),
    /// What a completed response said, with the calls it asked for.
    Said {
        text: &'a str,
        calls: &'a [Wanted],
        /// The response's output items and their mark, when journaled.
        items: Option<(&'a [String], &'a str)>,
    },
    /// The agent's kept output items stopped being sent here.
    Dropped,
}

/// A model. It sees only what was released to it.
pub trait Model: Send {
    fn next(&mut self, agent: AgentId, released: &[Released]) -> Vec<ModelStep>;

    /// The steps of several agents that are ready at once, in the order
    /// given. A model that can have their requests in flight together does
    /// (#526); the default asks one after another.
    fn next_many(&mut self, requests: &[(AgentId, Vec<Released>)]) -> Vec<Vec<ModelStep>> {
        requests
            .iter()
            .map(|(agent, released)| self.next(*agent, released))
            .collect()
    }

    /// The row every agent's conversation starts with, before anything else
    /// it is told (#846): the project's and the operator's instruction
    /// files, as the host pinned them for this session. A cut or a rewind
    /// never drops it.
    fn brief(&mut self, _row: &str) {}

    /// Leave `tool` out of the list the model is offered (#892). The host
    /// refuses it all the same.
    fn withhold(&mut self, _tool: &str) {}

    /// The model and effort the session is on; `None` for a model that has
    /// no names to choose.
    fn choice(&self) -> Option<crate::event::ModelChoice> {
        None
    }

    /// Name this model in every request from the next one on (#848).
    fn choose(&mut self, _agent: AgentId, _choice: &crate::event::ModelChoice) {}

    /// Take back into the agent's conversation what passed before this
    /// process started (a resume), in order. Nothing is asked. A model that
    /// keeps no conversation has nothing to take back.
    fn recall(&mut self, _agent: AgentId, _past: Past<'_>) {}

    /// Put `released` into the agent's conversation and return the exact
    /// bytes its request will carry, for the model-request site (#454). A
    /// model that returns bytes sends those bytes, and `next_many` then
    /// does not release the same rows again; a model with no wire returns
    /// `None`.
    fn assemble(&mut self, _agent: AgentId, _released: &[Released]) -> Option<String> {
        None
    }

    /// The request assembled for `agent` is held, not sent: drop it.
    fn forget(&mut self, _agent: AgentId) {}

    /// Cut the agent's conversation back to before its `passed`-th prompt
    /// (counted over the prompts that reached the model), dropping that
    /// prompt and all after it. `false` when it cannot (#454).
    fn rewind(&mut self, _agent: AgentId, _passed: usize) -> bool {
        false
    }

    /// Cut the agent's conversation to its newest `keep` items when the
    /// `owed` rows to put back afterwards fit (#457). A model that keeps
    /// no conversation of its own cannot be cut.
    fn cut(
        &mut self,
        _agent: AgentId,
        _keep: usize,
        _owed: usize,
        _summary: Option<&str>,
    ) -> crate::event::Cut {
        crate::event::Cut::Unsupported
    }

    /// What a cut would do now (#854); none when this model keeps no
    /// conversation. It is asked only between turns, so a call that still
    /// waits was interrupted, and is closed as the next prompt would.
    fn weigh(&mut self, _agent: AgentId) -> Option<crate::event::Weight> {
        None
    }

    /// The bytes of the request for a summary of what a cut keeping `keep`
    /// items drops, for the model-request site; none when this model writes
    /// no summary.
    fn digest_request(&mut self, _agent: AgentId, _keep: usize, _words: &str) -> Option<String> {
        None
    }

    /// Send those bytes. The conversation does not change.
    fn digest(&mut self, _agent: AgentId, _bytes: &str) -> crate::event::Digest {
        crate::event::Digest {
            text: Err("this model writes no summary".to_owned()),
            used: None,
        }
    }
}

/// One consultation: the site, the agent, the call it judges and, after
/// the call returned, its outcome.
#[derive(Clone, Copy, Debug)]
pub struct Asked<'a> {
    pub site: Site,
    pub agent: AgentId,
    pub call: Option<&'a Call>,
    pub outcome: Option<&'a Outcome>,
    /// The text the site is about: the agent's text this turn at the stop
    /// site, the operator's prompt at the prompt site.
    pub said: Option<&'a str>,
}

/// Writfold at a site. The real implementation calls Core in process
/// under a closed posture (#483); it never lives in this crate.
pub trait Policy {
    fn consult(&mut self, asked: Asked<'_>) -> Verdict;

    /// A turn of `agent` opens with the prompt that would be its `at`-th
    /// to reach the model, said before the prompt's site (#1193).
    fn opening(&mut self, _agent: AgentId, _at: usize) {}

    /// The operator goes back to before the `passed`-th such prompt, said
    /// before the model's adapter does it (#1193). An error refuses the
    /// rewind, and nothing may have changed then.
    fn rewinding(&mut self, _agent: AgentId, _passed: usize) -> Result<(), String> {
        Ok(())
    }

    /// A child was added (#725), named by the profile it was spawned with:
    /// a stop rule that names agent types judges its stop by this name.
    fn started(&mut self, _agent: AgentId, _kind: &str) {}

    /// The background tasks of `agent` that run, said before its stop
    /// site is consulted (#989): the facts `task.running:<id>`.
    fn running(&mut self, _agent: AgentId, _tasks: &[u64]) {}

    /// A skill was put in `agent`'s context by the host, as a spawned
    /// profile's start does (#531): record it as that agent's own load.
    fn loaded(&mut self, _agent: AgentId, _skill: &str) -> Result<(), String> {
        Ok(())
    }

    /// What the agent's stop would owe right now, by the same rules the
    /// stop site applies, read only: `Some(None)` is nothing, `Some(Some(
    /// next step))` is a step still owed, and `None` is a policy that
    /// cannot say. The host asks after every settled call.
    fn owes(&mut self, _agent: AgentId) -> Option<Option<String>> {
        None
    }

    /// A call was refused before it ran (#456): a way out the operator can
    /// take, as a question with options, or `None`. The host raises it as a
    /// request no call waits on; nothing is ever run for it.
    fn way_out(&mut self, _agent: AgentId, _call: &Call) -> Option<crate::question::Question> {
        None
    }

    /// After `call` returned (#956): a widening the operator may grant,
    /// raised as a way out is.
    fn after(&mut self, _agent: AgentId, _call: &Call) -> Option<crate::question::Question> {
        None
    }

    /// The operator chose `label` of a way out: carry it out and say what
    /// was done, in one line. Replay never carries a choice out.
    fn settle(&mut self, _about: &str, _label: &str) -> String {
        String::new()
    }
}

/// The tools a session has. A name outside it cannot be dispatched.
pub trait Tools: Sync {
    fn find(&self, name: &str) -> Option<&dyn Tool>;

    /// A child was given tree number `number` (#526): make it and root the
    /// child's tools in it. A tree that cannot be made refuses the child's
    /// calls with the reason.
    fn grow(&self, _agent: AgentId, _number: u64) {}

    /// Carry out an order about a background task (#989). A host that runs
    /// none says so.
    fn task(&self, _order: &crate::event::TaskOrder) -> Result<(), String> {
        Err("this host leaves no command running".into())
    }

    /// What the box about a call that would leave its command running has
    /// to name, asked before its verdict is heard.
    fn task_foreseen(&self, _call: &Call) -> Option<crate::event::TaskFact> {
        None
    }

    /// Whether a call the engine let go is about a background task, and the
    /// fact the engine is to decide before it runs, or why it cannot run.
    /// `rights` are the caller's, the ones a tool would be given.
    fn task_fact(
        &self,
        _call: &Call,
        _rights: crate::tool::Rights,
    ) -> Option<Result<crate::event::TaskFact, String>> {
        None
    }

    /// What happened to the tasks since the last time: exits, ages and ends
    /// a result has said.
    fn task_facts(&self) -> Vec<crate::event::TaskFact> {
        Vec::new()
    }

    /// Whether a call the model asked for needs the network without
    /// saying so in its arguments (a `kb gate run` of a gate that declares
    /// it, #456). The answer is journaled with the call and is never asked
    /// again, so a replay does not depend on the host.
    fn needs_network(&self, _agent: AgentId, _tool: &str, _subject: &str) -> bool {
        false
    }

    /// The folders a call the model asked for wants shown, resolved by the
    /// host (#981); journaled with the call, like [`Self::needs_network`].
    fn shows(&self, _agent: AgentId, _tool: &str, _args: &str) -> Vec<crate::event::Shown> {
        Vec::new()
    }

    /// The child's turn ended: seal its tree as a commit and say what it
    /// came to, in one line (empty for nothing to say).
    fn seal(&self, _agent: AgentId) -> String {
        String::new()
    }
}

/// The session journal (#470): every event the engine applied and, for
/// each dispatched call, an intent written and synced before it runs.
/// It lives outside the KB and every tracked root. Once a write fails the
/// journal is incomplete, and every later intent must fail too.
pub trait Journal {
    /// The engine is about to apply `event`.
    fn applied(&mut self, event: &Event) -> Result<(), String>;
    /// `call` is about to run: its intent is durable when this returns `Ok`.
    fn intent(&mut self, call: &Call) -> Result<(), String>;

    /// Everything written so far is on disk. A journal that keeps nothing
    /// has nothing to lose.
    fn durable(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// A call was released (#527): one line for it, with its call id. The
    /// manifest of a child's report counts these lines and nothing else.
    fn released(&mut self, release: &crate::engine::report::Release) -> Result<(), String>;
    /// What the released lines written so far say about `agent`.
    fn counts(&self, agent: AgentId) -> crate::engine::report::Tally;
}
