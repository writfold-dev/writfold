//! The three things the engine cannot do itself. The edge implements
//! them: a provider client, Core's policy in process, and tool adapters.
//! The mocks in [`crate::mock`] implement them with canned answers.
use crate::{
    event::Released,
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
    Done,
}

/// A model. It sees only what was released to it.
pub trait Model {
    fn next(&mut self, agent: AgentId, released: &[Released]) -> Vec<ModelStep>;
}

/// One consultation: the site, the agent, the call it judges and, after
/// the call returned, its outcome.
#[derive(Clone, Copy, Debug)]
pub struct Asked<'a> {
    pub site: Site,
    pub agent: AgentId,
    pub call: Option<&'a Call>,
    pub outcome: Option<&'a Outcome>,
    /// The agent's text this turn, at the stop site.
    pub said: Option<&'a str>,
}

/// Writfold at a site. The real implementation calls Core in process
/// under a closed posture (#483); it never lives in this crate.
pub trait Policy {
    fn consult(&mut self, asked: Asked<'_>) -> Verdict;
}

/// The tools a session has. A name outside it cannot be dispatched.
pub trait Tools {
    fn find(&self, name: &str) -> Option<&dyn Tool>;
}
