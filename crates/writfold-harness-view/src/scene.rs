//! The scene: what the engine has shown so far, as blocks and agent rows.
use std::collections::{BTreeMap, BTreeSet};
use writfold_harness::{
    did::Did,
    event::{Count, ModelChoice, Spent, View},
    id::{AgentId, CallId},
    site::{Parts, Site},
    turn::Ended,
};

mod agents;
mod asks;
mod calls;
pub use calls::RUNS_LONG;
pub use calls::Unsure;
mod mail;
pub(crate) mod models;
mod opening;
pub use opening::Opening;
mod reply;
mod spent;
pub use asks::AskRow;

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

/// Everything shown.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Scene {
    pub blocks: Vec<Block>,
    pub agents: Vec<AgentRow>,
    /// The requests waiting for the operator, the first shown (#551).
    pub asks: Vec<AskRow>,
    /// The approvals given, those in force and those spent (`/approvals`).
    pub approvals: Vec<writfold_harness::event::Granted>,
    /// The model the operator chose in this session, if any (#848).
    pub model: Option<ModelChoice>,
    /// The model each agent's requests name, and who named it (#976).
    models: BTreeMap<AgentId, (ModelChoice, writfold_harness::children::Source)>,
    /// The newest statement of limits, with the agent and its request's
    /// number (#881).
    pub limits: Option<(AgentId, u64, writfold_harness::event::Stated)>,
    /// What was used on each model, by its ID.
    pub by_model: BTreeMap<String, Spent>,
    /// The model of the main agent's last request that was counted (#1130).
    main_ran: Option<ModelChoice>,
    /// The branch the work tree is on (#560).
    pub branch: Option<String>,
    /// How the work tree stands against `HEAD` (#949).
    pub tree: writfold_harness::event::Tree,
    /// Confirm mode is on (#550); the status line names it.
    pub confirm: bool,
    /// The prompts submitted to the main agent, in order: what a rewind
    /// offers (#454).
    pub prompts: Vec<String>,
    /// What the operator typed that waits for the next request (#872).
    pub waiting: Vec<String>,
    /// The start is taking a while (#927).
    pub starting: bool,
    /// The seconds each agent's request waits to be sent again.
    resting: std::collections::BTreeMap<AgentId, u64>,
    /// Words that were not sent, until the loop puts them in the editor.
    pub given_back: Option<String>,
    /// Each agent's last refused stop this turn: what an unsettled end
    /// still owes, kept in its status after the turn.
    owed: Vec<(AgentId, String)>,
    /// The skills the main agent holds, by ID (`/skills`).
    pub loaded: BTreeSet<String>,
    /// The agents whose last request failed, until their turn ends.
    broke: BTreeSet<AgentId>,
    /// The requests that failed: whose, the number and why.
    pub failed: Vec<(AgentId, u64, String)>,
    /// Calls that were running when an interrupt, a stop or a resume
    /// ended them: an intent and no outcome.
    uncertain: Vec<Unsure>,
    /// The edge's clock, and when the main agent's turn began by it.
    now_ms: u64,
    turn_since: Option<u64>,
    /// What the agent rows were painted with this turn (#1130).
    pub(crate) held: crate::rows::Painted,
}

fn title(tool: &str) -> String {
    let mut letters = tool.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// A call's head: `Run(ls)`. A listing's subject is the engine's own form;
/// it is shown as the model gave it, `Search(paths: *)`.
fn called(tool: &str, subject: &str) -> String {
    match subject
        .strip_prefix("--paths ")
        .filter(|_| tool == "search")
    {
        Some(paths) => format!("{}(paths: {paths})", title(tool)),
        None => format!("{}({subject})", title(tool)),
    }
}

/// A host block's head from an injection's source: `skill:rust` reads
/// `Skill(rust)`, `session-start` reads `Session(start)`.
fn host_head(source: &str) -> String {
    let split = source.split_once(':').or_else(|| source.split_once('-'));
    match split {
        Some((kind, rest)) if !kind.is_empty() && !rest.is_empty() => {
            format!("{}({rest})", title(kind))
        }
        _ => title(source),
    }
}

fn ended(how: Ended) -> &'static str {
    match how {
        Ended::Settled => "done",
        Ended::Unsettled => "ended with work owed",
        Ended::Declined => "prompt refused",
        Ended::Held => "stopped: a result could not be recorded",
        Ended::Interrupted => "stopped by you",
    }
}

fn block(agent: AgentId, kind: BlockKind, head: String, open: bool) -> Block {
    Block {
        agent,
        kind,
        call: None,
        head,
        body: String::new(),
        tail: String::new(),
        did: Vec::new(),
        failed: false,
        refusal: None,
        facts: Vec::new(),
        open,
        rev: 0,
        lines: 0,
        since: None,
        ran_s: 0,
        live: false,
    }
}

impl Scene {
    fn push(&mut self, block: Block) {
        self.close_text(block.agent);
        self.blocks.push(block);
    }

    /// An agent's streaming text ends when anything else of its happens.
    fn close_text(&mut self, agent: AgentId) {
        for block in &mut self.blocks {
            if block.agent == agent && block.kind == BlockKind::Text && block.open {
                block.open = false;
                block.rev = block.rev.wrapping_add(1);
            }
        }
    }

    fn status(&mut self, agent: AgentId, status: String, active: bool) {
        if let Some(row) = self.agents.iter_mut().find(|row| row.agent == agent) {
            row.status = status;
            if active && !row.active {
                row.before = row.tokens.unwrap_or(0);
                row.stopped = None;
            }
            row.active = active;
            if active {
                row.ended = None;
                row.retired = false;
            }
        }
    }

    fn injected(&mut self, agent: AgentId, source: &str, text: &str) {
        self.holds(agent, source.strip_prefix("skill:"));
        let mut fresh = block(agent, BlockKind::Host, host_head(source), false);
        let told = (start::instructions(text))
            .filter(|_| source == writfold_harness::instructions::SOURCE)
            .map(|(head, rows, trailer)| {
                fresh.head = head;
                (rows, trailer)
            });
        match told.or_else(|| start::split(text).filter(|_| source == start::SOURCE)) {
            Some((summary, trailer)) => {
                fresh.body = summary;
                fresh.tail = trailer;
            }
            None => fresh.body = text.to_owned(),
        }
        fresh.lines = fresh.body.split('\n').count();
        self.push(fresh);
    }

    /// An agent's turn ended. A root's end retires its children's rows.
    fn ended(&mut self, agent: AgentId, how: Ended) {
        let root = self
            .agents
            .iter()
            .any(|row| row.agent == agent && row.parent.is_none());
        for row in &mut self.agents {
            if row.agent == agent {
                row.ended = Some(how);
            }
            if root && row.parent.is_some() {
                row.retired = true;
            }
        }
    }

    /// What the policy says the stop owes now, read after a call settled:
    /// replaces what the last refused stop said.
    fn owes_now(&mut self, agent: AgentId, what: Option<&str>) {
        self.owed.retain(|(who, _)| *who != agent);
        if let Some(what) = what {
            self.owed.push((agent, what.to_owned()));
        }
    }

    /// A refusal: a stop's is what the turn still owes.
    fn refused(&mut self, agent: AgentId, site: Site, shown: Refusal) {
        if site == Site::Stop {
            self.owed.retain(|(who, _)| *who != agent);
            let owes = shown.parts.as_ref().and_then(|parts| parts.owes.clone());
            // The next step is short; what is owed is whole in the refusal.
            let what = shown.fix.clone().or(owes);
            let what = what.unwrap_or_else(|| shown.reason.clone());
            self.owed.push((agent, what));
        }
        let mut fresh = block(agent, BlockKind::Refusal, String::new(), false);
        fresh.refusal = Some(shown);
        self.push(fresh);
    }

    /// What the agent's turn still owes: the last refused stop's open
    /// step, until the next prompt or a settled end.
    pub fn owes(&self, agent: AgentId) -> Option<&str> {
        let (_, what) = self.owed.iter().find(|(who, _)| *who == agent)?;
        Some(what.as_str())
    }

    /// How many calls ended without an outcome.
    pub fn uncertain(&self) -> usize {
        self.uncertain.len()
    }

    /// Those calls, for `/status`.
    pub fn unsure(&self) -> &[Unsure] {
        &self.uncertain
    }

    /// The count was carried into this sitting, or ended (#972).
    fn counted(&mut self, count: Count) {
        match count {
            Count::Carried => self.uncertain.iter_mut().for_each(|one| one.earlier = true),
            Count::Dismissed => self.uncertain.clear(),
        }
    }

    /// Whether the agent has a turn at work now.
    pub fn working(&self, agent: AgentId) -> bool {
        (self.agents.iter()).any(|row| row.agent == agent && row.active)
    }

    /// What the main agent's turn is at, for the line over the prompt.
    pub fn phase(&self) -> Phase {
        if self.starting {
            return Phase::Starting;
        }
        if !self.asks.is_empty() {
            return Phase::Asking;
        }
        if let Some(seconds) = self.resting.values().max() {
            return Phase::Resting(*seconds);
        }
        let mut open = (self.blocks.iter().rev())
            .take_while(|block| block.kind != BlockKind::Prompt)
            .filter(|block| block.agent == AgentId::MAIN && block.open);
        match open.next().map(|block| block.kind) {
            Some(BlockKind::Text) => Phase::Writing,
            Some(BlockKind::Call) => Phase::Running,
            _ => Phase::Thinking,
        }
    }

    fn rest(&mut self, agent: AgentId, seconds: u64) {
        match seconds {
            0 => self.resting.remove(&agent),
            _ => self.resting.insert(agent, seconds),
        };
    }

    /// A turn ended: what is owed settles or is named in the status.
    fn turn_ended(&mut self, agent: AgentId, how: Ended) {
        self.close_text(agent);
        // An interrupt ends a wait without a word.
        self.resting.remove(&agent);
        if how == Ended::Settled {
            self.owed.retain(|(who, _)| *who != agent);
        }
        let owed = (self.owed.iter()).find(|(who, _)| *who == agent);
        // A request the provider refused ends a turn as a stop does, and
        // nobody stopped it.
        let broke = self.broke.remove(&agent) && how == Ended::Interrupted;
        let status = match (how, owed) {
            _ if broke => "failed".to_owned(),
            (Ended::Unsettled, Some((_, what))) => format!("{}; next: {what}", ended(how)),
            _ => ended(how).to_owned(),
        };
        self.status(agent, status, false);
        self.ended(agent, how);
    }

    /// The context was cut (#457).
    /// A refusal as the engine shows it.
    fn refused_view(&mut self, view: &View) {
        let View::Refused {
            agent,
            site,
            reason,
            fix,
            head,
            parts,
            ..
        } = view
        else {
            return;
        };
        let shown = Refusal {
            site: site.name().to_owned(),
            reason: reason.clone(),
            fix: fix.clone(),
            head: (head.as_ref()).map(|(tool, subject)| called(tool, subject)),
            parts: parts.clone(),
        };
        self.refused(*agent, *site, shown);
    }

    /// A message goes back to the editor, after one that already does.
    fn gave_back(&mut self, text: &str) {
        self.given_back = Some(match self.given_back.take() {
            Some(before) => format!("{before}\n\n{text}"),
            None => text.to_owned(),
        });
    }

    /// Apply one change from the engine.
    pub fn apply(&mut self, view: &View) {
        match view {
            View::AgentModel {
                agent,
                choice,
                source,
            } => self.agent_model(*agent, choice, *source),
            View::AgentAdded {
                agent,
                parent,
                name,
            } => self.added(*agent, *parent, name),
            View::Owes { agent, what } => self.owes_now(*agent, what.as_deref()),
            View::Mode(mode) => self.confirm = *mode == writfold_harness::event::Mode::Confirm,
            View::Usage { .. } | View::Limits { .. } => self.responded(view),
            View::Loaded { skill, text } => self.operator_loaded(skill, text),
            View::RequestFailed {
                agent,
                request,
                reason,
            } => self.request_failed(*agent, *request, reason),
            // A ref name may hold any character Git allows: shown escaped.
            View::Model(choice) => self.chose(choice),
            View::Uncertain(count) => self.counted(*count),
            View::Tree(tree) => self.tree = *tree,
            View::Branch(name) => self.branch = name.as_deref().map(crate::decide::escape),
            View::MailQueued { .. }
            | View::MailDelivered { .. }
            | View::MailBounced { .. }
            | View::MailRefused { .. } => self.mail(view),
            View::AgentStatus { agent, status } => self.status(*agent, status.clone(), true),
            View::Prompt { agent, text } => {
                self.owed.retain(|(who, _)| who != agent);
                self.prompted(*agent, text);
                self.push(block(*agent, BlockKind::Prompt, text.clone(), false));
                self.status(*agent, "thinking".to_owned(), true);
            }
            View::Text { agent, text } => self.text(*agent, text),
            View::Waiting { texts } => self.waiting.clone_from(texts),
            View::GivenBack { text } => self.gave_back(text),
            View::Delta { agent, text } => self.delta(*agent, text),
            View::Resting { agent, seconds } => self.rest(*agent, *seconds),
            View::CallStarted {
                agent,
                call,
                tool,
                subject,
            } => self.started(*agent, *call, tool, &crate::decide::escape(subject)),
            View::CallOutput { call, chunk } => self.output(*call, chunk),
            View::CallFinished {
                call,
                status,
                trailer,
                did,
            } => self.finished(*call, *status, trailer, did),
            View::Refused { .. } => self.refused_view(view),
            View::Notice { agent, text } => {
                self.push(block(*agent, BlockKind::Notice, text.clone(), false));
            }
            View::Injected {
                agent,
                source,
                text,
            } => self.injected(*agent, source, text),
            View::TurnEnded { agent, how } => self.agent_done(*agent, *how),
            View::Compacted { agent, cut } => self.compacted(*agent, cut),
            View::Rewound { agent, keep } => self.rewound(*agent, *keep),
            View::Asked { .. } | View::Closed { .. } => self.ask_view(view),
            View::Approvals { held } => self.approvals.clone_from(held),
        }
    }
}

mod rewind;
pub mod start;
#[cfg(test)]
mod tests;
