//! Mocks: a scripted model, canned tools and a toy policy.
//!
//! They exist so the engine, the view and the terminal can run end to end
//! with no provider, no repository and no KB. **The policy here is not
//! Writfold's**: it refuses what its table says and knows nothing of
//! guards, gates or receipts. Core's policy is wired at the edge (#452).
use crate::{
    event::Released,
    id::AgentId,
    port::{Asked, Model, ModelStep, Policy, Tools},
    site::{Parts, Site, Verdict},
    tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool},
    wants::{Act, Places, Wants},
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub mod demo;

/// A model that says what its script says, one batch per request.
#[derive(Debug, Default)]
pub struct ScriptedModel {
    /// What a cut would do, for a test of one; none keeps no conversation.
    pub weight: Option<crate::event::Weight>,
    scripts: BTreeMap<AgentId, VecDeque<Vec<ModelStep>>>,
    /// Agents whose request after the last scripted one is never answered.
    held: BTreeSet<AgentId>,
    /// Everything released to the model, in order, for tests to inspect.
    pub seen: Vec<(AgentId, Released)>,
    /// Every rewind it was asked for: the agent and the prompts kept.
    pub rewound: Vec<(AgentId, usize)>,
}

impl ScriptedModel {
    pub fn script(&mut self, agent: AgentId, batches: Vec<Vec<ModelStep>>) {
        self.scripts.insert(agent, batches.into());
    }

    /// Never answer `agent` once its script is used up, and let nothing
    /// end the wait: what an end that cannot finish is tested against.
    pub fn hold(&mut self, agent: AgentId) {
        self.held.insert(agent);
    }
}

impl Model for ScriptedModel {
    fn stage(&mut self, agent: AgentId, released: &[Released]) {
        for row in released {
            self.seen.push((agent, row.clone()));
        }
    }

    fn weigh(&mut self, _agent: AgentId) -> Option<crate::event::Weight> {
        self.weight
    }

    fn rewind(&mut self, agent: AgentId, passed: usize) -> bool {
        self.rewound.push((agent, passed));
        true
    }

    fn next(&mut self, agent: AgentId, released: &[Released]) -> Vec<ModelStep> {
        for row in released {
            self.seen.push((agent, row.clone()));
        }
        let scripted = self.scripts.get_mut(&agent).and_then(VecDeque::pop_front);
        while scripted.is_none() && self.held.contains(&agent) {
            std::thread::park();
        }
        scripted.unwrap_or_else(|| vec![ModelStep::Done])
    }
}

/// One row of the toy policy: refuse at `site` while `until` was not seen.
#[derive(Clone, Debug)]
pub struct Owed {
    pub site: Site,
    /// Only this agent, when given.
    pub agent: Option<AgentId>,
    /// Only calls of this kind, when given.
    pub kind: Option<Kind>,
    /// Only calls whose subject contains this.
    pub subject: &'static str,
    /// The `tool subject` of a recorded call that meets it.
    pub until: &'static str,
    pub reason: &'static str,
    pub fix: &'static str,
    /// The rule's id, what it owes and its file, as Core's judged row has
    /// them; none shows the refusal as its sentence alone.
    pub rule: Option<[&'static str; 3]>,
}

/// A policy that refuses by table and records every call it is shown.
#[derive(Debug, Default)]
pub struct MockPolicy {
    pub owed: Vec<Owed>,
    /// `tool subject` of every call recorded at a post site.
    pub recorded: Vec<String>,
    /// Every consultation, in order, for tests to inspect.
    pub asked: Vec<(Site, Option<String>)>,
}

impl MockPolicy {
    fn unmet(&self, site: Site, agent: AgentId, call: Option<&Call>) -> Option<&Owed> {
        self.owed.iter().find(|row| {
            row.site == site
                && row.agent.is_none_or(|only| only == agent)
                && call.is_none_or(|asked| {
                    row.kind.is_none_or(|kind| kind == asked.kind)
                        && asked.subject.contains(row.subject)
                })
                && !self.recorded.iter().any(|seen| seen == row.until)
        })
    }
}

impl Policy for MockPolicy {
    /// The first stop row not yet met, as its next step.
    fn owes(&mut self, agent: AgentId) -> Option<Option<String>> {
        Some(
            self.unmet(Site::Stop, agent, None)
                .map(|row| row.fix.to_owned()),
        )
    }

    fn met_for(&mut self, agent: AgentId, call: &Call) -> Option<bool> {
        Some(self.unmet(Site::PreTool, agent, Some(call)).is_none())
    }

    fn consult(&mut self, asked: Asked<'_>) -> Verdict {
        let (site, agent, call) = (asked.site, asked.agent, asked.call);
        let named = call.map(|asked| format!("{} {}", asked.tool, asked.subject));
        self.asked.push((site, named.clone()));
        if let Some(row) = self.unmet(site, agent, call) {
            let mut verdict = Verdict::deny(row.reason, row.fix);
            verdict.parts = row.rule.map(|[rule, owes, file]| {
                Box::new(Parts {
                    rule: Some(rule.to_owned()),
                    owes: Some(owes.to_owned()),
                    file: Some(file.to_owned()),
                    deny: false,
                    times: 1,
                    carried: false,
                    brought: Vec::new(),
                })
            });
            return verdict;
        }
        match (site, named) {
            (Site::PostTool | Site::SubagentReturn, Some(name)) => {
                // One word, so the trailer reads back (`Receipt::parse`).
                // A question's words are not an id: its call is.
                let record = match call {
                    Some(asked) if asked.kind == Kind::Ask => format!("ledger:ask:{}", asked.id.0),
                    _ => format!("ledger:{}", name.replace(' ', ":")),
                };
                self.recorded.push(name);
                Verdict::recorded(&record)
            }
            _ => Verdict::pass(),
        }
    }
}

/// A tool that answers from a table of `subject -> reply`.
#[derive(Debug)]
pub struct Canned {
    pub name: &'static str,
    pub kind: Kind,
    pub replies: Vec<Reply>,
}

/// One canned reply.
#[derive(Clone, Debug)]
pub struct Reply {
    pub subject: &'static str,
    pub progress: &'static [&'static str],
    pub text: &'static str,
    pub source: &'static str,
    pub coverage: Coverage,
}

impl Tool for Canned {
    fn name(&self) -> &'static str {
        self.name
    }

    fn kind(&self) -> Kind {
        self.kind
    }

    fn effects(&self, _: AgentId, _: &Call, _: &dyn Places) -> Result<Wants, String> {
        Ok(Wants::one(match self.kind {
            Kind::Read => Act::Read,
            Kind::Write | Kind::Worktree => Act::Write,
            Kind::Shell => Act::Run,
            Kind::Kb => Act::Kb,
            Kind::Skill => Act::Skill,
            Kind::Spawn => Act::Spawn,
            Kind::Mail => Act::Mail,
            Kind::Deliver => Act::Deliver,
            Kind::Publish => Act::Publish,
            Kind::Push => Act::Push,
            Kind::Commit | Kind::Forward => Act::Commit,
            Kind::Web => Act::Fetch,
            Kind::Ask => Act::Ask,
            Kind::Report => Act::Report,
        }))
    }

    fn run(
        &self,
        call: &Call,
        _: &crate::claim::Claims<'_>,
        progress: &mut dyn FnMut(&str),
    ) -> Outcome {
        let reply = self
            .replies
            .iter()
            .find(|row| call.subject.contains(row.subject));
        let Some(reply) = reply else {
            return Outcome {
                did: Vec::new(),
                pictures: Vec::new(),
                status: Status::Error,
                text: format!("{}: nothing canned for {}", self.name, call.subject),
                receipt: Receipt {
                    record: None,
                    source: None,
                    coverage: Coverage::Unknown,
                    lines: None,
                },
            };
        };
        for line in reply.progress {
            progress(line);
        }
        Outcome {
            did: Vec::new(),
            pictures: Vec::new(),
            status: Status::Ok,
            text: reply.text.to_owned(),
            receipt: Receipt {
                record: None,
                source: Some(reply.source.to_owned()),
                coverage: reply.coverage,
                lines: None,
            },
        }
    }
}

/// The tools of a mock session.
#[derive(Debug, Default)]
pub struct MockTools {
    pub tools: Vec<Canned>,
}

impl Tools for MockTools {
    fn find(&self, name: &str) -> Option<&dyn Tool> {
        self.tools
            .iter()
            .find(|tool| tool.name == name)
            .map(|tool| -> &dyn Tool { tool })
    }
}

/// A journal kept in memory, for tests (#470). `fail_after` makes every
/// write fail once that many events were written; a failed write leaves
/// it incomplete, so every later intent fails too.
#[derive(Debug, Default)]
pub struct MemoryJournal {
    pub events: Vec<crate::event::Event>,
    pub intents: Vec<crate::id::CallId>,
    pub fail_after: Option<usize>,
    pub broken: bool,
    pub releases: Vec<crate::engine::report::Release>,
}

impl crate::port::Journal for MemoryJournal {
    fn applied(&mut self, event: &crate::event::Event) -> Result<(), String> {
        if self.broken
            || self
                .fail_after
                .is_some_and(|limit| self.events.len() >= limit)
        {
            self.broken = true;
            return Err("disk full".into());
        }
        self.events.push(event.clone());
        Ok(())
    }

    fn intent(&mut self, call: &crate::tool::Call, _: &crate::tool::Allowed) -> Result<(), String> {
        if self.broken {
            return Err("an earlier write failed".into());
        }
        self.intents.push(call.id);
        Ok(())
    }

    fn released(&mut self, release: &crate::engine::report::Release) -> Result<(), String> {
        if self.broken {
            return Err("an earlier write failed".into());
        }
        self.releases.push(*release);
        Ok(())
    }

    fn given(&mut self, _: crate::id::AgentId, _: &[crate::event::Released]) -> Result<(), String> {
        match self.broken {
            true => Err("an earlier write failed".into()),
            false => Ok(()),
        }
    }

    fn counts(&self, agent: crate::id::AgentId) -> crate::engine::report::Tally {
        crate::engine::report::fold(&self.releases, agent)
    }
}
