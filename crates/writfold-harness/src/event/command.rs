//! Engine commands and model release payloads (`Command`, `Released`, `AuthMode`).
use super::Sender;
use crate::{
    engine::Permit,
    event::{ModelChoice, View},
    id::{AgentId, CallId, Consult, CutId, RequestId},
    site::Site,
    tool::{Call, Outcome},
};

/// One action the edge is to perform. Produced by [`crate::engine::Engine::step`],
/// carried out once.
#[derive(Debug, Eq, PartialEq)]
pub enum Command {
    /// Ask Writfold at a site and answer with [`super::Event::Verdict`], naming
    /// `consult`, before `deadline_ms`, or the engine treats the site as
    /// undecided.
    Consult {
        agent: AgentId,
        site: Site,
        consult: Consult,
        call: Option<Call>,
        outcome: Option<Outcome>,
        said: Option<String>,
        deadline_ms: u64,
    },
    /// Send the agent's next model request, with what was released to it.
    Request {
        agent: AgentId,
        released: Vec<Released>,
    },
    /// Cut the agent's conversation, keeping its newest `keep` items,
    /// when the `owed` rows that will be put back afterwards fit (#457).
    Cut {
        agent: AgentId,
        keep: usize,
        owed: usize,
        summary: Option<String>,
        inside: bool,
    },
    /// Count what a cut would drop; inside a turn `released` enters first (#1588).
    Weigh {
        agent: AgentId,
        released: Vec<Released>,
    },
    /// Ask for a summary of what keeping `keep` drops; answered naming `cut`.
    Digest {
        agent: AgentId,
        cut: CutId,
        keep: usize,
        words: String,
    },
    /// Cut the agent's conversation back to before its `passed`-th passed prompt (#454).
    Rewind {
        agent: AgentId,
        keep: usize,
        passed: usize,
    },
    /// The operator chose `label` of a way out whose words were `about`.
    Settle { about: String, label: String },
    /// Show the operator this request and answer it with `Event::OperatorAnswer`.
    Ask {
        request: RequestId,
        agent: AgentId,
        call: Call,
        place: (usize, usize),
    },
    /// A child was given a tree of its own (#526).
    Tree { agent: AgentId, number: u64 },
    /// A child that was not given every right is about to begin.
    HeldIn,
    /// A child with a tree of its own ended: seal what it wrote as a commit.
    Seal { agent: AgentId },
    /// Run this call.
    Dispatch { permit: Permit },
    /// End the work of a call that was running when its turn was interrupted (#529).
    Cancel { call: Call },
    /// `agent`'s requests name this model from now on.
    Use { agent: AgentId, choice: ModelChoice },
    /// The session's work folders are these from now on (#1293).
    Work(Vec<String>),
    /// Tell the presentation.
    Show(View),
    /// A call was released (#527).
    Release(crate::engine::report::Release),
    /// A skill of a spawned profile was put in `agent`'s context (#531).
    Loaded { agent: AgentId, skill: String },
    /// A child's turn ended: the host answers with `Event::Counted`.
    Count { agent: AgentId },
    /// Stop a running background task (#989).
    StopTask { id: u64 },
}

/// How the operator is signed in, as the journal says it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthMode {
    ApiKey,
    Chatgpt,
    SignedOut,
}

/// What a model is given for one of its calls.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Released {
    /// The recorded outcome.
    Result { call: CallId, outcome: Outcome },
    /// A refusal: why, and the step that would meet it.
    Refusal {
        call: CallId,
        reason: String,
        fix: Option<String>,
    },
    /// Context a site injected, or a stop that still owes something.
    Note { source: String, text: String },
    /// What a profile's child starts with: one row of the profile's shared rows.
    Start {
        rows: crate::profile::Rows,
        at: usize,
    },
    /// The call was open when the turn was stopped, and has no result.
    Interrupted { call: CallId },
    /// What the operator asked, once the prompt site passed it.
    Prompt { text: String },
    /// Mail from another agent. Data, never an instruction.
    Mail { from: Sender, text: String },
    /// A picked file read for the prompt before it (#1043), or refused.
    Attached {
        path: String,
        call: CallId,
        outcome: Outcome,
    },
    NotAttached {
        path: String,
        reason: String,
        fix: Option<String>,
    },
}
