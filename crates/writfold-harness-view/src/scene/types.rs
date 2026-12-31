//! Transcript block kinds, turn phase, refusal, and report fact types.
use writfold_harness::{event::PasteBlock, site::Parts};

/// Raw prompt text and its pasted blocks kept on a `BlockKind::Prompt` block
/// for compact rendering, pager expansion, and byte-exact copy (#1467).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PromptPaste {
    pub raw: String,
    pub blocks: Vec<PasteBlock>,
}

/// What a block is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BlockKind {
    Prompt,
    Text,
    Call,
    Refusal,
    Notice,
    /// The operator chose a model or an effort.
    Chosen,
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
