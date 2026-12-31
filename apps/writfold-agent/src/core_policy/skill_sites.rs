//! Session start, skill loads and skills a call owes (#466).
//!
//! Session start injects what `writfold kb hook session-start` prints
//! (Core's hook, run in process), then when to draft a report, and opens the
//! session ledger. A
//! `skill` call is judged at the skill-load site: an undeclared skill is
//! refused with the declared ones, a declared one goes to Core's guard
//! site like any call. A call refused only for `saw:skill:<id>` of
//! declared skills is handled by `native::policy::prerequisite`: the host
//! loads the skill as its own recorded call and injects it, and the call
//! is refused once (or judged again, without `ONCE`). Required rows (the
//! start packet, each skill loaded) are injected again after a context cut.
mod start_packet;

use super::CorePolicy;
use crate::{skills, tools};
use serde_json::Value;
use writfold_core::guard::{Decision, Fact};
use writfold_core::native::policy::{Prereq, judge, prerequisite};
use writfold_core::site::{Basis, Posture};
use writfold_harness::tool::Allowed;
use writfold_harness::wants::{Act, Unread, Want};
use writfold_harness::{
    event::{Command, View},
    id::CallId,
    site::{Injection, Verdict},
    tool::{Call, Kind, Outcome, Status, perform},
};
use writfold_harness_view::declared::Declared;
use writfold_kb::guard::{ledger, site::Sited};

/// When the model is to draft a report (#889): the last lines of the start
/// packet.
pub(super) const REPORTING: &str = "Reports: when a Writfold tool does something its description does not allow, draft a report with the `report` tool, once per fault, then go on. Describe the tool's behaviour, not this project. A refusal by one of the project's rules is not a fault of the tool.";

/// Whether satisfying a prerequisite refuses the call once (the direction
/// RFC's rule) rather than judging it again at once. The owner's open
/// question; `prerequisite`'s `once`.
pub const ONCE: bool = true;

/// What the host's own load of a skill for `agent` holds: the plan for the
/// session's own agent, and nothing for a child, which is given the text.
/// Its rights are not known here, and it may call `skill` itself.
fn hosted_load(skill: &tools::Skill, load: &Call) -> Outcome {
    let mut held = vec![Want::tree(Act::Skill)];
    if load.agent == writfold_harness::id::AgentId::MAIN {
        held.push(Want::tree(Act::Plan));
    }
    let allowed = Allowed::host(held);
    perform(skill, load, (&allowed, &Unread), &mut |_| {})
}

impl CorePolicy {
    /// A skill the main agent was given: its row outlives a cut, and its
    /// digest is what it holds (#851).
    pub(super) fn hold(&mut self, id: &str, text: &str, digest: Option<String>) {
        self.keep_row(skills_row(id, text));
        if let Some(digest) = digest {
            self.held.insert(id.to_owned(), digest);
        }
    }

    /// The first prompt of the session: Core's session-start packet, and
    /// the ledger opened. A ledger that cannot be opened starts no turn.
    pub(super) fn start(&mut self) -> Verdict {
        if self.started {
            return Verdict::pass();
        }
        if let Err(why) = self.open_ledger().and_then(|()| self.record_given(0)) {
            return Verdict::deny(
                &format!("the session cannot start: its ledger cannot be opened: {why}"),
                "put the KB under Git (git init) and free its Git directory, then start a new session",
            );
        }
        self.started = true;
        let mut verdict = Verdict::pass();
        if let Some(text) = start_packet::build_start_packet(self) {
            let row = Injection {
                source: "session-start".into(),
                text,
                required: true,
            };
            self.required.push(row.clone());
            verdict.injected.push(row);
        }
        verdict
    }

    fn open_ledger(&self) -> Result<(), String> {
        let path = ledger::path(&self.ws, &self.session).ok_or("the KB is not under Git")?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        (std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path))
        .map(|_| ())
        .map_err(|e| format!("{}: {e}", path.display()))
    }

    /// What the engine showed: the skills the conversation holds follow it,
    /// and a rewind takes back the rows loaded after its point (#1189).
    pub(crate) fn saw(&mut self, views: &[View]) {
        for view in views {
            if !self.holdings.saw(view) {
                continue;
            }
            let holdings = &self.holdings;
            self.required.retain(|row| {
                let skill = row.source.strip_prefix("skill:");
                skill.is_none_or(|id| holdings.holds(id))
            });
            self.held.retain(|id, _| holdings.holds(id));
            self.satisfied.clear();
        }
    }

    /// A resumed session: what the replay of its journal showed is followed
    /// as the live session followed it (#868). A row here holds no text: a
    /// cut puts back a skill's present bytes, and drops one it cannot load.
    /// The digest each was given at is the ledger's.
    pub(crate) fn recall(&mut self, replayed: &[Command]) {
        let views = replayed.iter().filter_map(|command| {
            let Command::Show(view) = command else {
                return None;
            };
            Some(view.clone())
        });
        self.saw(&views.collect::<Vec<_>>());
        let ids: Vec<String> = self.holdings.skills().map(str::to_owned).collect();
        let lines = ledger::path(&self.ws, &self.session).map(|path| ledger::read(&path).lines);
        for id in ids {
            let digest = (lines.iter().flatten().rev())
                .filter(|line| line.actor == "main" && line.subject == id)
                .find_map(|line| line.digest.clone());
            if let Some(digest) = digest {
                self.held.insert(id.clone(), digest);
            }
            self.keep_row(skills_row(&id, ""));
        }
    }

    /// The context was cut: every required row again, and no read of a
    /// file is credit for an edit any more (#457). A cut the model's
    /// adapter then refuses leaves the context but not the credit: the
    /// safe side.
    ///
    /// A skill row is put back as the current bytes: the skill is loaded
    /// again as the host's own call, so its ledger line (with the digest of
    /// those bytes) is written after the cut line. A skill that cannot be
    /// loaded any more is dropped: its old text is not put back.
    pub(super) fn compacted(&mut self) -> Verdict {
        // A context cut changes no edit view (#1584); the ledger's cut line
        // still ends what `saw:` rules count.
        self.held.clear();
        // The instructions stay in front of the conversation through a cut,
        // so the agent still has them: said again after the cut line.
        self.credit_given(0);
        // Rebuild the start packet from the KB as it stands now (#984) so
        // checkpoints written since session start are reflected, and log it.
        if let Some(fresh_text) = start_packet::build_start_packet(self) {
            start_packet::record_start_refresh(self, &fresh_text);
            let row = Injection {
                source: "session-start".into(),
                text: fresh_text,
                required: true,
            };
            if let Some(slot) = self
                .required
                .iter_mut()
                .find(|r| r.source == "session-start")
            {
                *slot = row;
            } else {
                self.required.insert(0, row);
            }
        }
        let ids: Vec<String> = (self.required.iter())
            .filter_map(|row| row.source.strip_prefix("skill:").map(str::to_owned))
            .collect();
        for id in ids {
            let template = Call {
                net: false,
                shows: Vec::new(),
                commit: None,
                id: CallId(u64::MAX),
                agent: writfold_harness::id::AgentId::MAIN,
                tool: "skill".into(),
                kind: Kind::Skill,
                subject: id.clone(),
                args: String::new(),
            };
            if self.host_load(0, &template, &id).is_err() {
                self.required
                    .retain(|row| row.source != format!("skill:{id}"));
            }
        }
        Verdict {
            injected: (self.required.iter().cloned())
                .chain(self.goal_row())
                .collect(),
            ..Verdict::pass()
        }
    }

    /// A `skill` call: declared skills only, then Core's guard site.
    pub(super) fn skill_load(&mut self, agent: u32, call: &Call) -> Verdict {
        let id = call.subject.trim();
        let fact = self.skill.skills.fact(id);
        if judge(fact, Posture::Deny, Basis::NoRules) == Decision::Pass {
            return self.pre(agent, call);
        }
        let declared = self.skill.skills.declared();
        let why = match fact {
            Fact::Unknown => "is defined twice or its file does not parse",
            _ => "is not declared",
        };
        let fix = match declared.first() {
            Some(first) => format!("skill {first}"),
            None => format!("declare it in .writfold/skills/{id}.toml"),
        };
        Verdict::deny(
            &format!(
                "skill {id} {why}; declared skills: {}",
                if declared.is_empty() {
                    "none".to_owned()
                } else {
                    declared.join(", ")
                }
            ),
            &fix,
        )
    }

    /// The operator's load of a skill for the main agent (#851): judged at
    /// the skill-load site and recorded as the host's own load for a call
    /// that owes it is. The skill's text; or, when nothing was loaded, what
    /// the operator is told.
    pub(crate) fn operator_load(&mut self, id: &str) -> Result<String, String> {
        self.load_if_new(id)?
            .ok_or_else(|| format!("skill {id} is already in the conversation"))
    }

    /// The same for a skill a prompt names (#1669): `None` when the
    /// conversation holds it at its bytes, and nothing is loaded.
    pub(crate) fn load_if_new(&mut self, id: &str) -> Result<Option<String>, String> {
        let load = Call {
            net: false,
            shows: Vec::new(),
            commit: None,
            id: CallId(u64::MAX),
            agent: writfold_harness::id::AgentId::MAIN,
            tool: "skill".into(),
            kind: Kind::Skill,
            subject: id.to_owned(),
            args: String::new(),
        };
        let refused = |verdict: Verdict| format!("not loaded: {}", verdict.reason);
        self.pinned().map_err(refused)?;
        let judged = self.skill_load(0, &load);
        if judged.decision != Decision::Pass {
            return Err(refused(judged));
        }
        let now = hosted_load(&self.skill, &load);
        let digest = crate::site_event::skill_digest(&load, Some(&now));
        if digest.is_some_and(|digest| self.held.get(id) == Some(&digest)) {
            return Ok(None);
        }
        let row = self.host_load(0, &load, id).map_err(refused)?;
        Ok(Some(row.text))
    }

    /// The skills and the agent profiles, as the session started with them.
    pub(crate) fn declared(&self) -> Declared {
        Declared {
            skills: self.skill.skills.listed(),
            agents: crate::profiles::listed(&self.ws.root, &self.cwd),
        }
    }

    /// A refused call that owes only declared skills: what
    /// `prerequisite` says the host does. `None` leaves the refusal as is.
    pub(super) fn owed_skills(
        &mut self,
        agent: u32,
        call: &Call,
        sited: &Sited,
    ) -> Option<Prereqd> {
        let (rules, _) = writfold_kb::guard::rules::all(&self.ws.root, &self.cwd);
        let owed = skills::owed(
            &sited.rules,
            sited.delivery,
            sited.causes.len(),
            &rules,
            &self.skill.skills,
        );
        let ids = owed.clone().unwrap_or_default();
        // The bytes the skills declare now are part of the key: a skill
        // edited since the host loaded it is owed again.
        let bytes: Vec<String> = ids.iter().map(|id| self.declared_digest(id)).collect();
        let key = format!("{agent} {} {} {}", call.tool, call.subject, bytes.join(","));
        let satisfied = self.satisfied.contains(&key);
        match prerequisite(Fact::Unmet, owed.is_some(), satisfied, ONCE) {
            Prereq::Pass | Prereq::Owed => None,
            how @ (Prereq::SatisfyThenRefuse | Prereq::SatisfyThenJudge) => {
                self.satisfied.insert(key);
                let mut injected = Vec::new();
                for id in &ids {
                    match self.host_load(agent, call, id) {
                        Ok(row) => injected.push(row),
                        Err(refused) => return Some(Prereqd::Refused(refused)),
                    }
                }
                Some(match how {
                    Prereq::SatisfyThenRefuse => Prereqd::Refused(Verdict {
                        decision: Decision::Deny.into(),
                        reason: format!(
                            "this call owes the skill {}: the harness loaded it, recorded it and put it in your context; decide again with it",
                            ids.join(", ")
                        ),
                        fix: Some("retry the call if the skill still calls for it".into()),
                        injected,
                        record: None,
                        parts: None,
                    }),
                    _ => Prereqd::Judge(injected),
                })
            }
        }
    }

    /// The digest of a skill's declared bytes now (empty when unreadable).
    fn declared_digest(&self, id: &str) -> String {
        match writfold_kb::guard::skill_decl::declared(&self.ws.root, &self.cwd, id) {
            writfold_kb::guard::skill_decl::Decl::Declared { digest, .. } => digest,
            _ => String::new(),
        }
    }

    /// Load one skill as the host's own call: the skill tool runs, the
    /// post-tool site records it, and its text is a required row.
    fn host_load(&mut self, agent: u32, call: &Call, id: &str) -> Result<Injection, Verdict> {
        let load = Call {
            id: CallId(u64::MAX),
            tool: "skill".into(),
            kind: Kind::Skill,
            subject: id.to_owned(),
            args: String::new(),
            ..call.clone()
        };
        let done = hosted_load(&self.skill, &load);
        if done.status != Status::Ok {
            return Err(Verdict::deny(
                &format!(
                    "the skill {id} this call owes could not be loaded: {}",
                    done.text
                ),
                "writfold kb lint",
            ));
        }
        let recorded = self.post(agent, &load, Some(&done));
        if recorded.decision != Decision::Pass {
            return Err(recorded);
        }
        Ok(skills_row(id, &done.text))
    }

    /// A skill the host put in `agent`'s context at its start (#531): the
    /// load is that agent's own ledger line, as if it had called `skill`.
    /// Not a required row: only the agent's own context holds it.
    pub(super) fn record_load(&mut self, agent: u32, id: &str) -> Result<(), String> {
        let load = Call {
            net: false,
            shows: Vec::new(),
            commit: None,
            id: CallId(u64::MAX),
            agent: writfold_harness::id::AgentId(agent),
            tool: "skill".into(),
            kind: Kind::Skill,
            subject: id.to_owned(),
            args: String::new(),
        };
        let done = hosted_load(&self.skill, &load);
        if done.status != Status::Ok {
            return Err(done.text);
        }
        let path = ledger::path(&self.ws, &self.session).ok_or("the KB is not under Git")?;
        let event = crate::site_event::of(self, agent, &load, Some(&done));
        let skill = crate::site_event::skill_digest(&load, Some(&done));
        let line = ledger::line_with(&event, (self.now(), super::VIA, &self.cwd), skill);
        ledger::append(&path, &line).map_err(|why| format!("{}: {why}", path.display()))?;
        self.recorded = self.recorded.saturating_add(1);
        Ok(())
    }

    /// Keep `row` as the main agent's, to be put back after its cuts.
    pub(super) fn keep_row(&mut self, row: Injection) {
        self.required.retain(|kept| kept.source != row.source);
        self.required.push(row);
    }
}

/// A live rewind cut the conversation back to before prompt `keep` (#1193):
/// write a ledger `cut` line so reads and skill loads taken out of the
/// conversation are no longer credit, forget edit views, clear `satisfied`
/// so owed skills are loaded again when needed, and re-credit the project
/// instruction files that remain at the front of the conversation.
pub(super) fn rewind_ledger(
    policy: &mut CorePolicy,
    agent: writfold_harness::id::AgentId,
    keep: usize,
) {
    // Every view of the rewound agent is lost (#1584).
    policy.seen.rewound(agent);
    if agent == writfold_harness::id::AgentId::MAIN {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best effort; must not block rewind"
        )]
        let _ = ledger::cut_session(
            &policy.ws,
            &policy.session,
            policy.now(),
            "rewind",
            super::VIA,
        );
        policy.satisfied.clear();
        policy.saw(&[View::Rewound { agent, keep }]);
        policy.credit_given(0);
    }
}

/// One or more tool results or `@` attachments were withheld after a provider
/// refusal (#1598): revoke both `Seen` edit views and session ledger `saw:` credit.
pub(super) fn withheld_ledger(
    policy: &mut CorePolicy,
    agent: writfold_harness::id::AgentId,
    calls: &[CallId],
) {
    let actor = policy.names.actor_of(agent.0);
    for &call in calls {
        policy.seen.withheld(agent, call);
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best effort ledger revocation; Seen view is already Lost"
        )]
        let _ = ledger::withheld_session(
            &policy.ws,
            &policy.session,
            policy.now(),
            &actor,
            &call.0.to_string(),
            super::VIA,
        );
    }
}

/// A loaded skill's text, as a row.
pub(super) fn skills_row(id: &str, text: &str) -> Injection {
    Injection {
        source: format!("skill:{id}"),
        text: text.to_owned(),
        required: true,
    }
}

/// What the host did for a call that owed skills.
pub(super) enum Prereqd {
    /// Refuse the call with this verdict.
    Refused(Verdict),
    /// Judge the call again; these rows were injected.
    Judge(Vec<Injection>),
}

/// `additionalContext` of the session-start hook's JSON.
pub(super) fn start_packet(stdout: &str) -> Option<String> {
    let value: Value = serde_json::from_str(stdout).ok()?;
    value["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .map(str::to_owned)
}
