//! Presentation views emitted by the engine (`View`).
use super::{
    Answer, Closure, Compacted, Count, Granted, ModeShown, ModelChoice, ModesShown, PasteBlock,
    Sender, Spent, Stated, TaskView, Tree,
};
use crate::{
    id::{AgentId, CallId, RequestId},
    site::{Parts, Site},
    tool::Status,
    turn::Ended,
};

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
        blocks: Vec<Vec<PasteBlock>>,
    },
    /// Words that were not sent: they go back to the editor.
    GivenBack {
        text: String,
        blocks: Vec<PasteBlock>,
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
        /// Folded-on-arrival pasted blocks inside `text` (#1466).
        blocks: Vec<PasteBlock>,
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
        pictures: Vec<crate::tool::Picture>,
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
    Task(TaskView),
}

/// Build the `View::Injected` host block for one `TakenOut` notice (#1577).
pub fn taken_out_view(agent: AgentId, taken: &crate::tool::TakenOut) -> View {
    View::Injected {
        agent,
        source: crate::tool::picture::TAKEN_OUT_SOURCE.to_owned(),
        text: crate::tool::picture::taken_out_payload(taken),
    }
}

/// Build the `View::Injected` host block for a prompt's `@` attached rows (#1577).
pub fn attached_view(agent: AgentId, entries: &[crate::tool::AttachedRow]) -> View {
    View::Injected {
        agent,
        source: crate::tool::picture::ATTACHED_SOURCE.to_owned(),
        text: crate::tool::picture::attached_payload(entries),
    }
}
