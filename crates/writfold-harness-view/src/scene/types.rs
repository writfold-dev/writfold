//! What a scene holds: a block and its parts, a turn's phase, an agent's
//! row.
use super::*;

/// What a block is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlockKind {
    Prompt,
    Text,
    Call,
    Refusal,
    Notice,
    /// What the harness did itself: context a site injected (`◆`).
    Host,
    /// What the operator asked to be told: `/status`, `/usage`.
    Report,
}

/// What a turn is at.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    /// The session is not up yet (#927).
    Starting,
    /// A request waits for the operator.
    Asking,
    /// A call runs.
    Running,
    /// Words arrive.
    Writing,
    /// The model has the turn and has said nothing yet.
    Thinking,
    /// A busy provider is waited for before a request is sent again.
    Resting(u64),
}

/// What a refusal block shows: where, why, the parts of Core's judged rows
/// and the one next step (#558).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Refusal {
    /// The site's name: `pre-tool`, `stop`.
    pub site: String,
    /// Core's whole sentence, as the model was given it.
    pub reason: String,
    /// The one next step, as the model was given it.
    pub fix: Option<String>,
    /// `Tool(subject)` of the refused call; none for a stop, a session
    /// start or a prompt.
    pub head: Option<String>,
    pub parts: Option<Parts>,
}

/// One row of a report: a label and what is known.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Fact {
    pub label: String,
    pub text: String,
    /// What it says where `text` does not fit on one row.
    pub short: Option<String>,
}

/// One piece of the transcript.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Block {
    pub agent: AgentId,
    pub kind: BlockKind,
    pub call: Option<CallId>,
    /// The first line: a prompt, `Tool(subject)`, a refusal's reason.
    pub head: String,
    /// What streams in: model text, tool output.
    pub body: String,
    /// The closing line: a result's trailer, a refusal's fix.
    pub tail: String,
    /// Where a prompt names its picked paths (#1050).
    pub places: Vec<(usize, usize)>,
    /// What a call did, as its tool stated it.
    pub did: Vec<Did>,
    pub failed: bool,
    /// Set on a refusal block.
    pub refusal: Option<Refusal>,
    /// The facts of a report, in order.
    pub facts: Vec<Fact>,
    /// Whether the block can still change. A closed block never reopens.
    pub open: bool,
    /// Bumped on every change, so a layout can be reused while it holds.
    pub rev: u32,
    /// How many output lines the body holds, kept as they stream so a
    /// layout never has to count them.
    pub lines: usize,
    /// While a call runs: when it was first seen, in the edge's
    /// milliseconds, and the whole seconds since.
    pub since: Option<u64>,
    pub ran_s: u64,
    /// Text painted from the wire (`View::Delta`) that the engine's own
    /// `View::Text` has not yet replaced.
    pub live: bool,
}

/// One agent's status row.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentRow {
    pub agent: AgentId,
    pub parent: Option<AgentId>,
    pub name: String,
    pub status: String,
    pub active: bool,
    /// Tokens the agent has used, once its model has reported them.
    pub tokens: Option<u64>,
    /// Its requests, and the sums the provider reported (`/usage`).
    pub spent: Spent,
    /// The tokens its context held at its last response; not known before
    /// one, and not after a cut until the next.
    pub context: Option<u64>,
    /// How its last turn ended, while it is not at work.
    pub ended: Option<Ended>,
    /// A child whose parent's turn has ended: its row is no longer shown.
    pub retired: bool,
    /// Mail queued for this agent and not yet carried by a request.
    pub mail: u32,
    /// The tokens it had used when its turn began.
    pub before: u64,
    /// When it was first seen and when its turn ended, by the edge's clock.
    pub began: Option<u64>,
    pub stopped: Option<u64>,
}
