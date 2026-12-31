//! The enforcement catalogue: every point at which Writfold is consulted.
//!
//! A site is a fixed place in the engine, not a callback a project may
//! register or remove. What a site may do is one of three powers. No site
//! may rewrite a call: a changed call is a new call, judged from the start.
use writfold_core::guard::Decision;

/// Where the engine stops and asks. The order is the order of one task.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Site {
    /// A session opens or resumes: KB, run, policy and profile are bound.
    SessionStart,
    /// The operator submitted a prompt, or mail opened a child's turn.
    PromptSubmit,
    /// The next model request is assembled: required rows must be in it.
    ModelRequest,
    /// A skill is loaded: its instructions are pinned, its plan spliced.
    SkillLoad,
    /// The plan or goal changes: set, use, advance, skip, revise.
    PlanChange,
    /// Before any tool call, of every kind, from every agent and script.
    PreTool,
    /// After a call returned and before its result reaches a model.
    PostTool,
    /// A child agent is about to start with its grants and task.
    SubagentStart,
    /// A child's final report returns to its parent.
    SubagentReturn,
    /// An agent sends mail to another agent or a paired session.
    MailSend,
    /// Mail is placed in a recipient's next request.
    MailDeliver,
    /// The context is about to be cut.
    PreCompact,
    /// The context was cut: witnesses of what was seen start again.
    PostCompact,
    /// The model wants to end the turn.
    Stop,
    /// A candidate is prepared, checked or posted in a delivery mode.
    Deliver,
    /// A commit or a push leaves the worktree.
    Publish,
    /// The session ends.
    SessionEnd,
}

/// What Writfold may do at a site.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Powers {
    /// It may refuse, and the engine waits for the verdict before acting.
    pub blocks: bool,
    /// It may add context the model will see.
    pub injects: bool,
    /// It writes a record: a ledger line, a receipt, a draft.
    pub records: bool,
}

const fn powers(blocks: bool, injects: bool, records: bool) -> Powers {
    Powers {
        blocks,
        injects,
        records,
    }
}

impl Site {
    /// Every site, in task order.
    pub const ALL: [Site; 17] = [
        Site::SessionStart,
        Site::PromptSubmit,
        Site::ModelRequest,
        Site::SkillLoad,
        Site::PlanChange,
        Site::PreTool,
        Site::PostTool,
        Site::SubagentStart,
        Site::SubagentReturn,
        Site::MailSend,
        Site::MailDeliver,
        Site::PreCompact,
        Site::PostCompact,
        Site::Stop,
        Site::Deliver,
        Site::Publish,
        Site::SessionEnd,
    ];

    /// The name printed in refusals, logs and the guides.
    pub fn name(self) -> &'static str {
        match self {
            Site::SessionStart => "session-start",
            Site::PromptSubmit => "prompt-submit",
            Site::ModelRequest => "model-request",
            Site::SkillLoad => "skill-load",
            Site::PlanChange => "plan-change",
            Site::PreTool => "pre-tool",
            Site::PostTool => "post-tool",
            Site::SubagentStart => "subagent-start",
            Site::SubagentReturn => "subagent-return",
            Site::MailSend => "mail-send",
            Site::MailDeliver => "mail-deliver",
            Site::PreCompact => "pre-compact",
            Site::PostCompact => "post-compact",
            Site::Stop => "stop",
            Site::Deliver => "deliver",
            Site::Publish => "publish",
            Site::SessionEnd => "session-end",
        }
    }

    /// How long the engine waits for this site before it treats it as
    /// undecided. These are fail-closed bounds, far above the latency
    /// targets in the direction RFC.
    pub fn deadline_ms(self) -> u64 {
        match self {
            Site::SessionStart => 20_000,
            Site::Stop | Site::Deliver | Site::Publish => 10_000,
            Site::PromptSubmit
            | Site::ModelRequest
            | Site::SkillLoad
            | Site::PlanChange
            | Site::PreTool
            | Site::PostTool
            | Site::SubagentStart
            | Site::SubagentReturn
            | Site::MailSend
            | Site::MailDeliver
            | Site::PreCompact
            | Site::PostCompact
            | Site::SessionEnd => 2_000,
        }
    }

    /// The powers of each site. A site that records can fail to record,
    /// and then what it guards is withheld, so recording sites block too
    /// unless nothing is released after them.
    pub fn powers(self) -> Powers {
        match self {
            Site::SessionStart | Site::PromptSubmit | Site::SkillLoad => powers(true, true, true),
            Site::ModelRequest => powers(true, true, true),
            Site::MailDeliver => powers(true, true, false),
            Site::PlanChange | Site::Deliver | Site::Publish => powers(true, false, true),
            Site::PreTool | Site::SubagentStart | Site::MailSend => powers(true, true, true),
            Site::PostTool | Site::SubagentReturn | Site::PreCompact => powers(true, true, true),
            Site::Stop => powers(true, true, true),
            Site::PostCompact => powers(false, true, true),
            Site::SessionEnd => powers(false, false, true),
        }
    }
}

/// Context a site adds for the model.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Injection {
    /// Where the text came from: a record path, a skill id, a verb.
    pub source: String,
    pub text: String,
    /// A required row must survive every context cut or the request stops.
    pub required: bool,
}

/// A refusal's parts, as fields of Core's judged rows (#558). Nothing is
/// cut out of a sentence: a part Core did not state is `None`, and the
/// view prints Core's whole sentence in its place.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Parts {
    /// The refusing rules' ids, comma separated.
    pub rule: Option<String>,
    /// What is owed, as the rules state it.
    pub owes: Option<String>,
    /// The rules' files.
    pub file: Option<String>,
    /// A rule's own deny, which no answer lifts; false for something owed.
    pub deny: bool,
    /// How many times this same call was refused, this one included.
    pub times: u32,
    /// A stop refused only for what the last turn ended owing (#916).
    pub carried: bool,
    /// For a refused stop: per rule that refused, the rule with what
    /// brought it in, or `None` when that is not known (#916).
    pub brought: Vec<Option<String>>,
}

/// Where a question to the operator comes from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Origin {
    /// A rule written with `ask`: open lets it through and says so.
    Written,
    /// A refusal for something owed, put to the operator after the same
    /// call was refused twice. Nothing owed is let through for it: in open,
    /// where nobody is asked, it stays a refusal.
    Owed,
}

/// What a site rules. The three words are Core's; a question also says
/// where it comes from, so that no reader takes one kind for the other.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Ruling {
    Pass,
    Deny,
    Ask(Origin),
}

impl Ruling {
    /// Core's word for it.
    pub fn word(self) -> Decision {
        match self {
            Ruling::Pass => Decision::Pass,
            Ruling::Deny => Decision::Deny,
            Ruling::Ask(_) => Decision::Ask,
        }
    }
}

/// A bare `Ask` is a rule's own: a refusal that was escalated has to be
/// named as one.
impl From<Decision> for Ruling {
    fn from(word: Decision) -> Self {
        match word {
            Decision::Pass => Ruling::Pass,
            Decision::Deny => Ruling::Deny,
            Decision::Ask => Ruling::Ask(Origin::Written),
        }
    }
}

impl PartialEq<Decision> for Ruling {
    fn eq(&self, word: &Decision) -> bool {
        self.word() == *word
    }
}

/// One cell read by a policy verdict at judgement time (#1741).
/// Re-sampled right before the performer starts so a call never starts on a
/// stale pass.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CellStamp {
    /// Target identifier (path, ref, ledger, or policy file).
    pub target: String,
    /// Deterministic fingerprint captured when the verdict was made.
    pub at_judgement: u64,
}

/// One site's answer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Verdict {
    pub decision: Ruling,
    /// Why, in Core's words. Empty on a pass.
    pub reason: String,
    /// The one next step that would meet what is owed.
    pub fix: Option<String>,
    /// What the host did or found while judging (a skill it loaded, rows
    /// a lookup returned).
    pub injected: Vec<Injection>,
    /// The record this site wrote, when it records.
    pub record: Option<String>,
    /// The refusal's parts, when Core's judged rows gave them.
    pub parts: Option<Box<Parts>>,
}

impl Verdict {
    pub fn pass() -> Self {
        Verdict {
            decision: Ruling::Pass,
            reason: String::new(),
            fix: None,
            injected: Vec::new(),
            record: None,
            parts: None,
        }
    }

    /// A pass that wrote a record (a ledger line, a receipt, a draft).
    pub fn recorded(record: &str) -> Self {
        Verdict {
            record: Some(record.to_owned()),
            ..Verdict::pass()
        }
    }

    /// A refusal that names what is owed and the step that meets it.
    pub fn deny(reason: &str, fix: &str) -> Self {
        Verdict {
            decision: Ruling::Deny,
            reason: reason.to_owned(),
            fix: Some(fix.to_owned()),
            injected: Vec::new(),
            record: None,
            parts: None,
        }
    }

    /// What an unanswered site gets: the posture is closed, so no pass.
    pub fn expired(site: Site) -> Self {
        Verdict {
            decision: Ruling::Deny,
            reason: format!(
                "the {} site did not answer before its deadline; an undecided site never passes",
                site.name()
            ),
            fix: Some(
                "retry the call; if it repeats, inspect the hook named in the session log"
                    .to_owned(),
            ),
            injected: Vec::new(),
            record: None,
            parts: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_site_is_listed_once_in_task_order() {
        let mut sorted = Site::ALL;
        sorted.sort();
        assert_eq!(sorted, Site::ALL);
        for pair in Site::ALL.windows(2) {
            assert_ne!(pair[0], pair[1]);
            assert_ne!(pair[0].name(), pair[1].name());
        }
    }

    #[test]
    fn only_post_compact_and_session_end_cannot_block() {
        for site in Site::ALL {
            let open = matches!(site, Site::PostCompact | Site::SessionEnd);
            assert_eq!(site.powers().blocks, !open, "{}", site.name());
        }
    }

    #[test]
    fn an_expired_site_never_passes() {
        for site in Site::ALL {
            assert_eq!(Verdict::expired(site).decision, Decision::Deny);
        }
    }
}
