//! The scene: what the engine has shown so far, as blocks and agent rows.
use writfold_harness::{
    engine::UNCERTAIN,
    event::{ModelChoice, View},
    id::{AgentId, CallId},
    site::{Parts, Site},
    tool::Status,
    turn::Ended,
};

mod asks;
mod mail;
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
    pub failed: bool,
    /// Set on a refusal block.
    pub refusal: Option<Refusal>,
    /// Whether the block can still change. A closed block never reopens.
    pub open: bool,
    /// Bumped on every change, so a layout can be reused while it holds.
    pub rev: u32,
    /// How many output lines the body holds, kept as they stream so a
    /// layout never has to count them.
    pub lines: usize,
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
    /// The tokens its context held at its last response; not known before
    /// one, and not after a cut until the next.
    pub context: Option<u64>,
    /// How its last turn ended, while it is not at work.
    pub ended: Option<Ended>,
    /// A child whose parent's turn has ended: its row is no longer shown.
    pub retired: bool,
    /// Mail queued for this agent and not yet carried by a request.
    pub mail: u32,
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
    /// The branch the work tree is on (#560).
    pub branch: Option<String>,
    /// Confirm mode is on (#550); the status line names it.
    pub confirm: bool,
    /// The prompts submitted to the main agent, in order: what a rewind
    /// offers (#454).
    pub prompts: Vec<String>,
    /// Each agent's last refused stop this turn: what an unsettled end
    /// still owes, kept in its status after the turn.
    owed: Vec<(AgentId, String)>,
    /// Calls that were running when an interrupt, a stop or a resume
    /// ended them: an intent and no outcome.
    uncertain: usize,
}

fn title(tool: &str) -> String {
    let mut letters = tool.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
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
        Ended::Interrupted => "interrupted",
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
        failed: false,
        refusal: None,
        open,
        rev: 0,
        lines: 0,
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
            row.active = active;
            if active {
                row.ended = None;
                row.retired = false;
            }
        }
    }

    fn call(&mut self, call: CallId) -> Option<&mut Block> {
        self.blocks
            .iter_mut()
            .rev()
            .find(|block| block.call == Some(call))
    }

    /// Words from the wire: painted now, replaced by the engine's text.
    fn delta(&mut self, agent: AgentId, text: &str) {
        let open = self
            .blocks
            .iter_mut()
            .rev()
            .find(|block| block.agent == agent && block.kind == BlockKind::Text && block.open);
        match open {
            Some(block) if block.live => {
                block.body.push_str(text);
                block.rev = block.rev.wrapping_add(1);
            }
            _ => {
                let mut fresh = block(agent, BlockKind::Text, String::new(), true);
                fresh.body = text.to_owned();
                fresh.live = true;
                self.push(fresh);
            }
        }
        self.status(agent, "writing".to_owned(), true);
    }

    fn text(&mut self, agent: AgentId, text: &str) {
        let streaming = self
            .blocks
            .iter_mut()
            .rev()
            .find(|block| block.agent == agent && block.kind == BlockKind::Text && block.open);
        match streaming {
            Some(block) if block.live => {
                // What was painted from the wire gives way to the reply.
                block.body = text.to_owned();
                block.live = false;
                block.rev = block.rev.wrapping_add(1);
            }
            Some(block) => {
                block.body.push_str(text);
                block.rev = block.rev.wrapping_add(1);
            }
            None => {
                let mut fresh = block(agent, BlockKind::Text, String::new(), true);
                fresh.body = text.to_owned();
                self.push(fresh);
            }
        }
        self.status(agent, "writing".to_owned(), true);
    }

    fn started(&mut self, agent: AgentId, call: CallId, tool: &str, subject: &str) {
        let head = format!("{}({subject})", title(tool));
        self.status(agent, head.clone(), true);
        let mut fresh = block(agent, BlockKind::Call, head, true);
        fresh.call = Some(call);
        self.push(fresh);
    }

    fn output(&mut self, call: CallId, chunk: &str) {
        if let Some(block) = self.call(call) {
            block.body.push_str(chunk);
            block.body.push('\n');
            block.lines = block.lines.saturating_add(chunk.split('\n').count());
            block.rev = block.rev.wrapping_add(1);
        }
    }

    fn finished(&mut self, call: CallId, status: Status, trailer: &str) {
        if trailer == UNCERTAIN {
            self.uncertain = self.uncertain.saturating_add(1);
        }
        if let Some(block) = self.call(call) {
            block.tail = trailer.to_owned();
            block.failed = status != Status::Ok;
            block.open = false;
            block.rev = block.rev.wrapping_add(1);
        }
    }

    fn injected(&mut self, agent: AgentId, source: &str, text: &str) {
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

    fn usage(&mut self, agent: AgentId, tokens: u64, context: u64) {
        if let Some(row) = self.agents.iter_mut().find(|row| row.agent == agent) {
            row.tokens = Some(tokens);
            row.context = Some(context);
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
            let what = owes.or_else(|| shown.fix.clone());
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
        self.uncertain
    }

    /// Whether the agent has a turn at work now.
    pub fn working(&self, agent: AgentId) -> bool {
        (self.agents.iter()).any(|row| row.agent == agent && row.active)
    }

    /// A turn ended: what is owed settles or is named in the status.
    fn turn_ended(&mut self, agent: AgentId, how: Ended) {
        self.close_text(agent);
        if how == Ended::Settled {
            self.owed.retain(|(who, _)| *who != agent);
        }
        let owed = (self.owed.iter()).find(|(who, _)| *who == agent);
        let status = match (how, owed) {
            (Ended::Unsettled, Some((_, what))) => format!("{}; next: {what}", ended(how)),
            _ => ended(how).to_owned(),
        };
        self.status(agent, status, false);
        self.ended(agent, how);
    }

    /// The context was cut (#457).
    fn compacted(&mut self, agent: AgentId, (dropped, kept): (usize, usize), rows: usize) {
        let text = format!(
            "context cut: {dropped} items dropped, {kept} kept, {rows} required rows put back"
        );
        self.push(block(agent, BlockKind::Notice, text, false));
        if let Some(row) = self.agents.iter_mut().find(|row| row.agent == agent) {
            row.context = None;
        }
    }

    /// The tokens an agent's context holds, as far as its model has said.
    pub fn context(&self, agent: AgentId) -> Option<u64> {
        (self.agents.iter()).find(|row| row.agent == agent)?.context
    }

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
            head: (head.as_ref()).map(|(tool, subject)| format!("{}({subject})", title(tool))),
            parts: parts.clone(),
        };
        self.refused(*agent, *site, shown);
    }

    /// Apply one change from the engine.
    pub fn apply(&mut self, view: &View) {
        match view {
            View::AgentAdded {
                agent,
                parent,
                name,
            } => self.agents.push(AgentRow {
                agent: *agent,
                parent: *parent,
                name: name.clone(),
                status: "idle".to_owned(),
                active: false,
                tokens: None,
                context: None,
                ended: None,
                retired: false,
                mail: 0,
            }),
            View::Owes { agent, what } => self.owes_now(*agent, what.as_deref()),
            View::Mode(mode) => self.confirm = *mode == writfold_harness::event::Mode::Confirm,
            View::Usage {
                agent,
                tokens,
                context,
            } => self.usage(*agent, *tokens, *context),
            // A ref name may hold any character Git allows: shown escaped.
            View::Model(choice) => self.chose(choice),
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
            View::Delta { agent, text } => self.delta(*agent, text),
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
            } => self.finished(*call, *status, trailer),
            View::Refused { .. } => self.refused_view(view),
            View::Notice { agent, text } => {
                self.push(block(*agent, BlockKind::Notice, text.clone(), false));
            }
            View::Injected {
                agent,
                source,
                text,
            } => self.injected(*agent, source, text),
            View::TurnEnded { agent, how } => self.turn_ended(*agent, *how),
            View::Compacted {
                agent,
                dropped,
                kept,
                rows,
            } => self.compacted(*agent, (*dropped, *kept), *rows),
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
