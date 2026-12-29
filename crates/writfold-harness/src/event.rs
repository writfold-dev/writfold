//! What goes into the engine and what comes out.
//! [`Event`] changes the session, [`Command`] is what the engine causes and
//! [`View`] is what a presentation is told: no authority, never read back.
mod attach;
mod count;
mod granted;
mod limits;
mod model;
mod modes;
mod planned;
mod tree;
mod wanted;
mod work;
pub use attach::{Attach, PROMPT_BYTES, left_of, within};
pub use count::Count;
pub use granted::Granted;
pub use limits::{Resets, Stated, Window};
mod used;
pub use model::ModelChoice;
pub use modes::{Lasts, ModeShown, ModesShown, Now, Row, Says};
pub use planned::{NewTree, PlannedCommit};
pub use tree::Tree;
pub use used::{Reply, Spent, Used};
pub use wanted::{Named, Recorded, Said, Wanted};
pub use work::{WorkAsk, WorkBy, WorkPlace};
pub use writfold_core::native::authority::By;

use crate::{
    bus::Sender,
    engine::Permit,
    id::{AgentId, CallId, Consult, RequestId},
    site::{Parts, Site, Verdict},
    tool::{Call, Kind, Outcome, Status},
    turn::Ended,
};

/// One folder a call asks to have shown.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Shown {
    pub path: String,
    pub write: bool,
    /// The host takes it to hold a sign-in: never granted for a session.
    pub signin: bool,
    /// What the host found about it as a work folder (#1293).
    pub place: WorkPlace,
    /// The repositories inside a folder to write, whose Git state stays
    /// read-only in a work folder.
    pub repos: u32,
    /// A folder to write that holds Writfold's own, which is shown empty.
    pub own: bool,
}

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
}

/// One state change. The edge builds these; the engine never does IO.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Event {
    /// Time, sampled by the edge.
    Tick { now_ms: u64 },
    /// Time beside a running command. Only the named site clocks have not
    /// started yet. Replay cannot infer that from the worker's timing.
    TickBeside { now_ms: u64, unasked: Vec<Consult> },
    /// The operator submitted a prompt to an agent.
    Prompt { agent: AgentId, text: String },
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
    ModelText { agent: AgentId, text: String },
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
    ModelCalls { agent: AgentId, calls: Vec<Wanted> },
    /// What the provider reported one response used.
    ModelUsage {
        agent: AgentId,
        used: Used,
        /// The limits the response stated, and when it arrived (#880).
        stated: Option<Box<Stated>>,
    },
    /// The response failed or ended early; `reason` is safe to show.
    ModelFailed { agent: AgentId, reason: String },
    /// The model ended its turn.
    ModelDone { agent: AgentId },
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
    ItemsDropped { agent: AgentId, why: String },
    /// A running tool produced output. May be coalesced.
    ToolOutput { call: CallId, chunk: String },
    /// A tool returned.
    ToolReturned { call: CallId, outcome: Outcome },
    /// The operator interrupted an agent.
    Interrupt { agent: AgentId },
    /// The operator's word to a child (`m` in the picker): judged at
    /// mail-send like any send, then delivered with the child's next
    /// request, marked as the operator's. Lossless: it is journaled.
    OperatorMail { to: AgentId, text: String },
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
    SessionEnd { how: Option<Ended> },
    /// The edge asks to compact the main agent's context (#457): only
    /// between turns, after `pre-compact` passes. With the operator's words
    /// for the summary when they asked (`/compact`), else none.
    Compact { asked: Option<String> },
    /// What a [`Command::Weigh`] found; none from a model that keeps no
    /// conversation.
    Weighed {
        agent: AgentId,
        weight: Option<Weight>,
    },
    /// What a [`Command::Digest`] came to.
    Digested { agent: AgentId, digest: Digest },
    /// The operator rewinds an agent to before its prompt number `keep`
    /// (counted from 0 over every prompt submitted): that prompt and all
    /// after it leave the conversation, and the prompt can be edited and
    /// sent again. Only between turns. Answered by [`Event::Rewound`].
    Rewind { agent: AgentId, keep: usize },
    /// What the model's adapter did with a [`Command::Rewind`]: `done` when
    /// its conversation was cut back, else nothing changed.
    Rewound {
        agent: AgentId,
        keep: usize,
        done: bool,
    },
    /// What the model's adapter did with a [`Command::Cut`].
    Cut { agent: AgentId, cut: Cut },
    /// What the edge did with a [`Command::Seal`] (#526): one line saying
    /// what the child's own tree came to (its base, its commit, its paths),
    /// for the child's report. Empty when there is nothing to say.
    Sealed { agent: AgentId, note: String },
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
    WayOut { question: crate::question::Question },
    /// The operator loaded a skill for the main agent (#851): the host
    /// judged and recorded it, and its text goes out with the agent's next
    /// request.
    Loaded { skill: String, text: String },
    /// What the host did with a [`Command::Settle`], in one line the
    /// operator is shown.
    Settled { text: String },
    /// What became of the count of uncertain calls (#972). Journaled and
    /// replayed like any input.
    Uncertain(Count),
    /// The operator switched the mode (`Shift+Tab`, #550). Journaled and
    /// replayed like any input.
    Mode(Mode),
    /// The operator said yes in the box that says what open means; `keep`
    /// puts it in Shift+Tab for later sessions too (#1298).
    AllowOpen { keep: bool },
    /// The operator revoked a session approval (`/approvals`).
    Revoke { approval: u64 },

    /// A call that passed by a session approval starts: read it again.
    Starting { agent: AgentId, call: CallId },
    /// Read-only check of owed steps allowed once by the operator (#1702):
    /// one boolean per step, true when its rule now passes on its own.
    OwedRenewed { agent: AgentId, met: Vec<bool> },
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
    AuthChanged { mode: AuthMode },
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
}

pub use writfold_core::native::approval::{Answer, Mode};
pub use writfold_core::native::mode::{next as next_mode, within as mode_within};

pub use crate::compaction::{Compacted, Cut, Digest, Weight};

/// One effect for the edge to carry out. Not `Clone`: a [`Permit`] is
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
        /// The call's outcome, at a site after it returned (post-tool):
        /// what the record is written about.
        outcome: Option<Outcome>,
        /// The agent's text this turn, at the stop site: what a
        /// checkpoint draft keeps of the turn.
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
    /// Answered by [`Event::Cut`].
    Cut {
        agent: AgentId,
        keep: usize,
        owed: usize,
        /// Placed after the cut's marker, as the model's words.
        summary: Option<String>,
    },
    /// Count what a cut of the agent's conversation would drop. Answered by
    /// [`Event::Weighed`].
    Weigh { agent: AgentId },
    /// Ask the model, with no tools, for a summary of what a cut keeping
    /// `keep` items drops. Answered by [`Event::Digested`]; a summary that
    /// cannot be had does not stop the cut.
    Digest {
        agent: AgentId,
        keep: usize,
        words: String,
    },
    /// Cut the agent's conversation back to before its `passed`-th
    /// passed prompt (#454). Answered by [`Event::Rewound`], which says
    /// `keep` again.
    Rewind {
        agent: AgentId,
        keep: usize,
        passed: usize,
    },
    /// The operator chose `label` of a way out ([`Event::WayOut`]) whose
    /// words were `about`: the host carries it out and answers with
    /// [`Event::Settled`]. Replay carries nothing out.
    Settle { about: String, label: String },
    /// Show the operator this request and answer it with
    /// [`Event::OperatorAnswer`]. It names the first of the queue: the next
    /// is commanded when the one in front is answered or withdrawn. A
    /// request behind it was shown by its `View::Asked` and may be answered
    /// first.
    Ask {
        request: RequestId,
        agent: AgentId,
        call: Call,
        /// Which request this is of how many are waiting, from 1.
        place: (usize, usize),
    },
    /// A child was given a tree of its own (#526), number `number`
    /// ([`crate::engine::Tree::Own`]): the edge makes it before the child's
    /// first call and roots the child's tools in it. Not answered.
    Tree { agent: AgentId, number: u64 },
    /// A child that was not given every right is about to begin: said
    /// before its tree is made. Not answered.
    HeldIn,
    /// A child with a tree of its own ended: the edge seals what it wrote
    /// there as a commit and answers with [`Event::Sealed`]. The child's
    /// report waits for it.
    Seal { agent: AgentId },
    /// Run this call. Only the engine can make the permit, and only when
    /// the proved turn kernel answered `Dispatch` for it (#464).
    Dispatch { permit: Permit },
    /// End the work of a call that was running when its turn was
    /// interrupted (#529). The call is already closed as uncertain; this
    /// only tells the edge to stop the process, which ends its descendants
    /// with it. Not a result: nothing is recorded or released for it.
    Cancel { call: Call },
    /// `agent`'s requests name this model from now on: the main agent's
    /// after `/model`, a child's from its start. Not answered.
    Use { agent: AgentId, choice: ModelChoice },
    /// The session's work folders are these from now on (#1293): the
    /// host's tools take them as the work tree. Not answered.
    Work(Vec<String>),
    /// Tell the presentation.
    Show(View),
    /// A call was released (#527): the host journals one line for it,
    /// before any `Count` that follows it in the same step.
    Release(crate::engine::report::Release),
    /// A skill of a spawned profile was put in `agent`'s context before its
    /// task (#531): the host records the load as that agent's own, so
    /// `saw:skill:` is the child's, not borrowed from its parent.
    Loaded { agent: AgentId, skill: String },
    /// A child's turn ended: the host answers with [`Event::Counted`],
    /// the counts folded from the released lines the journal holds.
    Count { agent: AgentId },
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
    /// What a profile's child starts with: one row of the profile's shared
    /// rows (`at`), so every child of the profile holds the same bytes.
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

/// One change for a presentation to draw.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum View {
    /// What `/mode` shows.
    Modes(Box<ModesShown>),
    /// The count of uncertain calls was carried or ended (#972).
    Uncertain(Count),
    /// What the operator typed that waits for the main agent's next request,
    /// oldest first: all of it, each time it changes (#872).
    Waiting {
        texts: Vec<String>,
    },
    /// Words that were not sent: they go back to the editor.
    GivenBack {
        text: String,
    },
    /// Mail was queued for `to`; it waits for that agent's next request.
    MailQueued {
        from: Sender,
        to: AgentId,
        text: String,
    },
    /// The request that carries this mail was sent to `to`.
    MailDelivered {
        from: Sender,
        to: AgentId,
        text: String,
    },
    /// Mail that waited for `to` was returned to its sender: `to`'s turn
    /// ended, or mail-deliver refused it.
    MailBounced {
        from: Sender,
        to: AgentId,
        text: String,
        reason: String,
    },
    /// Mail that was never queued: the address names no one, two, or an
    /// agent that has ended; or mail-send refused it.
    MailRefused {
        from: Sender,
        to: String,
        text: String,
        reason: String,
    },
    /// The model `agent`'s requests name from here on (#976), and who
    /// named it: a child's at its start, the main agent's when it changes.
    AgentModel {
        agent: AgentId,
        choice: ModelChoice,
        source: crate::children::Source,
    },
    AgentAdded {
        agent: AgentId,
        parent: Option<AgentId>,
        /// The name its spawn asked for: the profile's, where it has one.
        /// A screen shows it plain (`spawn_args::plain`).
        name: String,
    },
    AgentStatus {
        agent: AgentId,
        status: String,
    },
    Prompt {
        agent: AgentId,
        text: String,
        /// Where it names a picked path (#1050).
        places: Vec<(usize, usize)>,
    },
    Text {
        agent: AgentId,
        text: String,
    },
    /// Words of the model's reply as they arrive on the wire. A host-side
    /// view only: the engine never emits it, no journal holds it, and the
    /// engine still gets one `ModelText` per step. The `Text` that follows
    /// carries the same words and replaces them where they were painted,
    /// so nothing depends on how the stream was chunked.
    Delta {
        agent: AgentId,
        text: String,
    },
    CallStarted {
        agent: AgentId,
        call: CallId,
        tool: String,
        subject: String,
    },
    CallOutput {
        call: CallId,
        chunk: String,
    },
    CallFinished {
        call: CallId,
        status: Status,
        trailer: String,
        did: Vec<crate::did::Did>,
    },
    Refused {
        agent: AgentId,
        call: Option<CallId>,
        site: Site,
        reason: String,
        fix: Option<String>,
        /// The refused call's tool and subject, when a call was refused:
        /// it never started, so this is the only place its head exists.
        head: Option<(String, String)>,
        /// The refusal's parts, from Core's judged rows (#558).
        parts: Option<Parts>,
    },
    Notice {
        agent: AgentId,
        text: String,
    },
    /// The tokens an agent has used so far, and those its context held at
    /// its last response, as its model reported them.
    Usage {
        agent: AgentId,
        spent: Spent,
        context: Option<u64>,
    },
    /// The limits the agent's request with this number stated (#880).
    Limits {
        agent: AgentId,
        request: u64,
        stated: Stated,
    },
    /// A skill the operator loaded for the main agent.
    Loaded {
        skill: String,
        text: String,
    },
    /// The agent's request with this number, from 1, failed, and why.
    RequestFailed {
        agent: AgentId,
        request: u64,
        reason: String,
    },
    /// The model the next request names.
    Model(ModelChoice),
    /// The branch the work tree is on, or `detached at 4f2a91c` (#560). A
    /// host-side view only, like `Delta`.
    Branch(Option<String>),
    /// How the work tree stands (#949). A host-side view only.
    Tree(Tree),
    /// A resume reconciled this call to the receipt its gate filed (#456):
    /// it is not uncertain, now or when it is closed (#1539). A host-side
    /// view only.
    Reconciled {
        call: CallId,
        receipt: String,
    },
    /// The operator recorded this call's attempt as failed (#1542): it is
    /// not uncertain either. A host-side view only.
    Abandoned(CallId),
    /// The main turn that ends next spent its whole `allowance` (#1581).
    OutOfRequests(u64),
    /// Where a child that ended ran, and what it was granted (#1585).
    Ran(AgentId, String),
    /// The operator looked at what this uncertain call may have changed and
    /// cleared it: it is not uncertain any more. A host-side view only.
    Cleared(CallId),
    /// Context a site injected for the model: shown as the harness's own
    /// block, so the operator sees what the model was given.
    Injected {
        agent: AgentId,
        source: String,
        text: String,
    },
    TurnEnded {
        agent: AgentId,
        how: Ended,
    },
    /// A request to the operator was raised and waits: `place` is its
    /// position in the queue, 0 for the one shown.
    Asked {
        request: RequestId,
        agent: AgentId,
        call: CallId,
        place: usize,
        tool: String,
        /// The exact bytes of what would run.
        subject: String,
        /// The command's words, when it is one plain argv: a session
        /// answer may then cover its first words.
        argv: Option<Vec<String>>,
        /// The question, when the request is an `ask` call's.
        question: Option<crate::question::Question>,
        /// The rung, the agent's reason, the folders and the digest of the
        /// call (#547).
        detail: Box<crate::detail::Detail>,
    },
    /// What the policy says the stop would owe now, read after a call
    /// settled; none when nothing is owed.
    Owes {
        agent: AgentId,
        what: Option<String>,
    },
    /// The mode in force, and where Shift+Tab may go from it.
    Mode(ModeShown),
    /// A request to the operator is closed.
    Closed {
        request: RequestId,
        how: Closure,
        /// A permission the operator answered: the answer, and their words
        /// with a no.
        answer: Option<(Answer, Option<String>)>,
    },
    /// The work folders, as they are from now on (#1293).
    Work {
        folders: Vec<String>,
    },
    /// A session approval was recorded or revoked.
    Approvals {
        held: Vec<Granted>,
    },
    /// The conversation was rewound to before prompt `keep` (#454).
    Rewound {
        agent: AgentId,
        keep: usize,
    },
    /// The context was cut and every required row put back (#457).
    Compacted {
        agent: AgentId,
        cut: Compacted,
    },
}

/// How a request to the operator came to be closed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Closure {
    /// The operator answered it.
    Answered,
    /// Its agent's turn ended while it waited.
    Withdrawn,
    /// Its wait passed `ask.wait_s`.
    Expired,
    /// The session resumed.
    Resumed,
}
