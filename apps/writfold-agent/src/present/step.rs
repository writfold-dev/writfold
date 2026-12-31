//! What the loop must do after an input.
use super::slash;
use writfold_harness::id::AgentId;
use writfold_harness_view::decide::Reply;

/// What the loop must do after an input.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Step {
    Continue,
    Submit(String),
    /// Take back what waits for the next request (#872).
    TakeBack,
    Interrupt,
    Quit,
    /// The operator stopped this agent from the picker.
    Stop(AgentId),
    /// The operator stopped this background task from the picker (#950).
    StopTask(u64),
    /// The operator wrote this line of mail to a child.
    Mail(AgentId, String),
    /// The operator answered requests in the box: one, or what Submit sent.
    Answer(Vec<Reply>),
    /// The operator switched the mode (#550).
    Mode(writfold_harness::event::Mode),
    /// The operator ran a command of the composer (`/`).
    Slash(slash::Command),
    /// The operator rewound to before this prompt (#454); its words are in
    /// the editor.
    Rewind(usize),
    /// The login box asks for work (store a key, sign in, stop).
    Auth(crate::login::Task),
    /// `/login [provider]`: the loop opens the screen (on that provider's row if named).
    Login(Option<String>),
    /// The box of a report draft was answered (#890).
    Report(writfold_harness_view::review_box::Choice),
    /// An answer of the first start's box (#1062).
    Offer(writfold_harness_view::offer_box::Choice),
    /// The box of a goal was answered (#1600).
    Goal(bool),
    /// The box of open was answered (#1298).
    Opened(writfold_harness_view::open_box::Opened),
    /// The mid-session provider switch consent box was answered (#1124).
    SendProvider(writfold_harness_view::open_box::SendProviderAnswer),
    /// Subagents may use this model from now on, or may not (#1010).
    Allow {
        id: String,
        on: bool,
    },
}
