//! What goes into the engine and what comes out.
//! [`Event`] changes the session, [`Command`] is what the engine causes and
//! [`View`] is what a presentation is told: no authority, never read back.
mod attach;
mod count;
mod granted;
mod limits;
mod model;
mod modes;
mod paste;
mod planned;
mod tasks;
mod tree;
mod view;
mod wanted;
mod work;
pub use attach::{Attach, PROMPT_BYTES, left_of, within};
pub use count::{Closure, Count};
pub use granted::Granted;
pub use limits::{Resets, Stated, Window};
mod used;
pub use model::ModelChoice;
pub use modes::{Lasts, ModeShown, ModesShown, Now, Row, Says};
pub use paste::{
    PasteBlock, count_label, count_lines_chars, format_prompt, join_prompts, shift_blocks,
};
pub use planned::{
    NewTree, PlannedCommit, PlannedForward, PlannedProposal, PlannedProposalFile, PlannedPush,
};
pub use tasks::{
    SessionPresence, SessionWord, Stopper, TaskConfig, TaskEvent, TaskHow, TaskView, how_words,
};
pub use tree::Tree;
pub use used::{Reply, Spent, Used};
pub use view::{View, attached_view, taken_out_view};
pub use wanted::{Named, Recorded, Said, Wanted};
pub use work::{Shown, WorkAsk, WorkBy, WorkPlace};
pub use writfold_core::native::authority::By;

use crate::{
    bus::Sender,
    engine::Permit,
    id::{AgentId, CallId, Consult, CutId, RequestId},
    site::{Site, Verdict},
    tool::{Call, Kind, Outcome},
    turn::Ended,
};

/// The host's configuration of a session (see [`Event::Configure`]).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Setup {
    pub standings: crate::standings::Standings,
    /// The host can give a child a tree of its own (#526).
    pub own_trees: bool,
    /// Only while replaying a sitting recorded before plain addresses (#1822).
    pub former_addresses: bool,
    /// No operator is at the terminal: a call that would ask is refused.
    pub no_operator: bool,
    pub requests: Option<u64>, // a turn's model requests (#1581)
    /// First and second context-cut marks in tokens, when set (#1588).
    pub compact: Option<(u64, u64)>,
}

/// One state change. The edge builds these; the engine never does IO.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Event {
    /// Time, sampled by the edge.
    Tick {
        now_ms: u64,
    },
    /// Time beside a running command. Only the named site clocks have not
    /// started yet. Replay cannot infer that from the worker's timing.
    TickBeside {
        now_ms: u64,
        unasked: Vec<Consult>,
    },
    /// The operator submitted a prompt to an agent.
    Prompt {
        agent: AgentId,
        text: String,
        /// Folded-on-arrival pasted blocks inside `text` (#1466).
        blocks: Vec<PasteBlock>,
    },
    /// What the prompt that follows brings with it (#1043).
    Attach(Box<Attach>),
    /// A site answered. `consult` names the wait it answers, as the
    /// [`Command::Consult`] gave it; an answer for any other wait changes
    /// nothing. `call` names the call it judged, if any.
    Verdict {
        agent: AgentId,
        site: Site,
        consult: Consult,
        call: Option<CallId>,
        verdict: Verdict,
    },
    /// The model produced text. May be coalesced before it gets here.
    ModelText {
        agent: AgentId,
        text: String,
    },
    /// The model asked for a call. The engine assigns its identity.
    ModelCall {
        agent: AgentId,
        tool: String,
        kind: Kind,
        subject: String,
        args: String,
    },
    /// One response asked for several calls: a batch, judged and run
    /// together and answered in the order written (#523). More than the
    /// limit is refused whole.
    ModelCalls {
        agent: AgentId,
        calls: Vec<Wanted>,
    },
    /// What the provider reported one response used.
    ModelUsage {
        agent: AgentId,
        used: Used,
        /// The limits the response stated, and when it arrived (#880).
        stated: Option<Box<Stated>>,
    },
    /// The response failed or ended early; `reason` is safe to show.
    ModelFailed {
        agent: AgentId,
        reason: String,
    },
    /// The model ended its turn.
    ModelDone {
        agent: AgentId,
    },
    /// The response's output items as the provider sent them, to be sent
    /// back to it (#912). Opaque: the engine reads none of it and no view
    /// shows it. `mark` says which provider, account and model made them.
    ModelItems {
        agent: AgentId,
        items: Vec<String>,
        mark: String,
    },
    /// Output items the adapter had kept are not sent again, and why: the
    /// cached start of this agent's requests ends before them.
    ItemsDropped {
        agent: AgentId,
        why: String,
    },
    /// A running tool produced output. May be coalesced.
    ToolOutput {
        call: CallId,
        chunk: String,
    },
    /// A tool returned.
    ToolReturned {
        call: CallId,
        outcome: Outcome,
    },
    /// The operator interrupted an agent.
    Interrupt {
        agent: AgentId,
    },
    /// External mail into the session: the operator's word to a child (`m` in
    /// the picker, `from: Sender::Operator`) or a calling program's message
    /// from the session inbox (`from: Sender::Program`, #1082). Judged at
    /// mail-send, then delivered with the recipient's next request. Lossless:
    /// it is journaled.
    OperatorMail {
        from: Sender,
        id: Option<String>,
        to: AgentId,
        text: String,
    },
    /// The operator takes back what they typed during the turn (#872).
    TakeBack,
    /// The session opens: `session-start` is asked once, before the first
    /// prompt (#466).
    SessionStart,
    /// The agent profiles the project declares, told once before the
    /// session starts (#531). Journaled: a resume spawns the same children.
    Profiles(Vec<crate::profile::Profile>),
    /// The session's model, the lists of models a child may run on and what
    /// each takes (#975), told at each start. Journaled: a resume chooses
    /// the same.
    Children(Box<crate::children::Told>),
    /// The instruction files the host loaded for the model and the ones it
    /// left out (#846): names, sizes and digests, never their text.
    Instructions(crate::instructions::Told),
    /// How the host configured the session: standings, own trees, whether
    /// an operator can be asked. Journaled and applied at its place in the
    /// journal, so a replay is configured exactly as the live session was
    /// when each call was judged, and a resumed session says its new
    /// configuration with a new one.
    Configure(Box<Setup>),
    /// The session closes with this end of the main turn: `session-end`
    /// is asked once and cannot block (#467).
    SessionEnd {
        how: Option<Ended>,
    },
    /// The edge asks to compact the main agent's context (#457): only
    /// between turns, after `pre-compact` passes. With the operator's words
    /// for the summary when they asked (`/compact`), else none.
    Compact {
        asked: Option<String>,
    },
    /// What a [`Command::Weigh`] found; none when no conversation is kept.
    Weighed {
        agent: AgentId,
        weight: Option<Weight>,
    },
    /// What a [`Command::Digest`] came to (`cut` names the cut, #1588).
    Digested {
        agent: AgentId,
        cut: CutId,
        digest: Digest,
    },
    /// The operator rewinds an agent to before prompt `keep` (#454).
    Rewind {
        agent: AgentId,
        keep: usize,
    },
    /// What the adapter did with a [`Command::Rewind`].
    Rewound {
        agent: AgentId,
        keep: usize,
        done: bool,
    },
    /// What the model's adapter did with a [`Command::Cut`].
    Cut {
        agent: AgentId,
        cut: Cut,
    },
    /// What the edge did with a [`Command::Seal`] (#526): one line saying
    /// what the child's own tree came to (its base, its commit, its paths),
    /// for the child's report. Empty when there is nothing to say.
    Sealed {
        agent: AgentId,
        note: String,
    },
    /// The operator answered a request (#546). It is journaled before it is
    /// applied. It takes the open request it names, wherever that stands in
    /// the queue; a late answer, a second answer, an answer for no open
    /// request or for other bytes changes nothing. `words` is how many leading words of a command a session
    /// answer covers (at least two, or the whole command if shorter).
    OperatorAnswer {
        request: RequestId,
        answer: Answer,
        words: usize,
        /// What the operator typed with a refusal ("no, and say what to do
        /// instead"): it reaches the model marked as the operator's.
        said: Option<String>,
        /// Also show the folders the box offered, read-only, until the
        /// session ends (#981). Nothing with a refusal.
        folders: bool,
        /// The digest of the call the box showed (`View::Asked`'s
        /// detail): journaled with the answer, so an approval names the
        /// exact call, and an answer for other bytes changes nothing.
        digest: String,
    },
    /// The operator answered a question the `ask` tool put (#549). Taken
    /// like [`Event::OperatorAnswer`]: only if its request is the one in
    /// front, and only a choice that was offered.
    OperatorChose {
        request: RequestId,
        choice: crate::question::Choice,
    },
    /// The host found a way out the operator can take (#456): attempts at
    /// a gate that do not reconcile, with the options that resolve them.
    /// It is raised as a request that no call waits on; the answer is
    /// [`Event::OperatorChose`], and [`Command::Settle`] carries the chosen
    /// label out. At most one is open, and one grant of each folder (#956).
    WayOut {
        question: crate::question::Question,
    },
    /// The operator loaded a skill for the main agent (#851): the host
    /// judged and recorded it, and its text goes out with the agent's next
    /// request.
    Loaded {
        skill: String,
        text: String,
    },
    /// What the host did with a [`Command::Settle`], in one line the
    /// operator is shown.
    Settled {
        text: String,
    },
    /// What became of the count of uncertain calls (#972). Journaled and
    /// replayed like any input.
    Uncertain(Count),
    /// The operator switched the mode (`Shift+Tab`, #550). Journaled and
    /// replayed like any input.
    Mode(Mode),
    /// The operator said yes in the box that says what open means; `keep`
    /// puts it in Shift+Tab for later sessions too (#1298).
    AllowOpen {
        keep: bool,
    },
    /// The operator revoked a session approval (`/approvals`).
    Revoke {
        approval: u64,
    },

    /// A call that passed by a session approval starts: read it again.
    Starting {
        agent: AgentId,
        call: CallId,
    },
    /// Read-only check of owed steps allowed once by the operator (#1702):
    /// one boolean per step, true when its rule now passes on its own.
    OwedRenewed {
        agent: AgentId,
        met: Vec<bool>,
    },
    /// Something asked of the work folders (#1293).
    Work(WorkAsk),
    /// `/approvals`: what is in force and what was given once, with digests.
    ListApprovals,
    /// The operator typed `/mode`: say what each mode asks, and who says so.
    ShowModes,
    /// The operator chose the model (`/model`, #848): used from the next
    /// request on, by every agent, and by a session resumed from here.
    Model(ModelChoice),
    /// The operator signed in or out (`/login`, `/logout`): the mode and
    /// nothing else, never a token, a key or an account. The engine moves
    /// no site for it; it is journaled so a session's file says when the
    /// credential changed.
    AuthChanged {
        mode: AuthMode,
    },
    /// What the journal's released lines say one agent did (#527): the
    /// manifest of its report is made from this and nothing the engine
    /// counted. Journaled like any input, so replay needs no counting.
    Counted {
        agent: AgentId,
        tally: crate::engine::report::Tally,
    },
    /// The session resumes from its journal: every request that was open
    /// is closed and never shown again, and no session approval by words is
    /// in force (`spec/HarnessAsk.tla`, `ReopenOnResume`, `KeepOnResume`).
    /// Folder approvals (#981) are kept. Each agent there then is told with
    /// its next request, in a row whose source is [`crate::engine::RESUMED_SOURCE`].
    Resumed,
    /// A goal transition driven through Core's proved `native::goal::step` (#1602).
    Goal {
        who: writfold_core::native::goal::Who,
        event: writfold_core::native::goal::Event,
    },
    Task(TaskEvent),
}

pub use writfold_core::native::approval::{Answer, Mode};
pub use writfold_core::native::mode::{next as next_mode, within as mode_within};

pub use crate::compaction::{Compacted, Cut, Digest, Weight};

/// One action the edge is to perform. Produced by [`crate::engine::Engine::step`],
/// carried out once.
#[derive(Debug, Eq, PartialEq)]
pub enum Command {
    /// Ask Writfold at a site and answer with [`Event::Verdict`], naming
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
        /// Host-assigned address of the asking agent (`main/tester`, #552).
        address: String,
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
    /// `agent` holds (or may ask for) these acts: its tool list follows them (#1066).
    Grants {
        agent: AgentId,
        acts: Vec<writfold_core::native::authority::Act>,
    },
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
    /// Record the final fate of a program-sent mail message (#1082).
    MailFate {
        id: String,
        fate: MailFate,
        reason: Option<String>,
    },
}

/// Final fate of a message sent by a calling program (#1082).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MailFate {
    Delivered,
    Refused,
    Bounced,
    Lapsed,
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
    Prompt {
        text: String,
        blocks: Vec<PasteBlock>,
    },
    /// Mail from another agent or the operator. Data, never an instruction.
    /// `from_address` is set by the host (`main/c0`, `operator`; #1838).
    Mail {
        from: Sender,
        from_address: String,
        text: String,
    },
    /// A picked file read for the prompt before it (#1043), or refused.
    Attached {
        path: String,
        call: CallId,
        outcome: Outcome,
    },
    NotAttached {
        call: Option<CallId>,
        path: String,
        reason: String,
        fix: Option<String>,
    },
}
