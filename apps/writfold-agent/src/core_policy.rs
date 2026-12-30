//! Core's policy at the harness sites, in process (#483).
//!
//! Every answer comes from Core: the guard site (`guard::site::decide`,
//! the same path `writfold kb guard check` takes) under a closed posture,
//! the stop rules (`guard::stop`), the session ledger (`guard::ledger`)
//! and the checkpoint drafts (`hook::draft`, #467). The decisions are Core's proved kernels:
//! `native::policy::judge` joins the pinned policy identity and the KB's
//! posture, `native::policy::escalate` decides what a repeated refusal
//! becomes, `native::policy::prerequisite` what the host does for a call
//! that owes a skill ([`skill_sites`]). Nothing here evaluates a rule.
use crate::{pin::Pin, refusal, site_event, tools};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::{path::Path, path::PathBuf, time::Instant};
use stop_input::{event_input, stop_input};
use writfold_core::guard::{Decision, Fact, combine};
use writfold_core::native::policy::{escalate, judge};
use writfold_core::site::{Basis, Posture};
#[cfg(test)]
use writfold_harness::turn::Ended;
use writfold_harness::{
    engine::STOP_LIMIT,
    id::AgentId,
    port::{Asked, Policy},
    question::Question,
    site::{Injection, Site, Verdict},
    tool::{Call, Kind, Outcome, Status},
};
use writfold_kb::{guard, guard::ledger, guard::site as guard_site, workspace::Workspace};

/// How many times the same refusal is shown before something owed is put
/// to the operator (`escalate_asks_after`).
pub const LIMIT: usize = 2;

/// The environment option that turns the prompt lookup on: how many rows
/// at most (#473). Off unless set; the same count the plugin's
/// `prompt_lookup` option gives under Claude Code.
pub const LOOKUP_OPTION: &str = "WRITFOLD_PROMPT_LOOKUP";

/// Who writes the harness's ledger lines.
pub const VIA: &str = "harness:writfold-agent";

/// One session's policy: the KB, the session, the pinned identity.
pub struct CorePolicy {
    pub(crate) ws: Workspace,
    pub(crate) cwd: PathBuf,
    /// The children's own trees (#526): a call is judged, recorded and run
    /// from the tree of the agent that made it.
    pub(crate) trees: crate::trees::Trees,
    pub(super) home: Option<PathBuf>,
    pub(crate) session: String,
    pin: Pin,
    clock: Option<i64>,
    refused: BTreeMap<String, usize>,
    recorded: usize,
    /// The `skill` tool, for skills the host loads itself.
    skill: tools::Skill,
    /// The tool roots, which an answer of the operator can add to (#956).
    pub(crate) roots: crate::roots::Shared,
    /// Rows that must survive a context cut.
    required: Vec<Injection>,
    /// The skills the main agent holds, at the digest it was given (#851).
    held: std::collections::BTreeMap<String, String>,
    /// Which skills its conversation holds, as the views tell it (#1189).
    holdings: holdings::Holdings,
    /// The instruction files of the project the model was given (#846).
    given: Vec<crate::instructions::Given>,
    /// The run the session is attached to: what `agent prepare` records in.
    pub(crate) run: Option<String>,
    started: bool,
    /// Reports are off (#892): the start packet does not speak of them.
    pub reports_off: bool,
    /// The most rows a prompt's lookup injects; 0 is off (#473).
    lookup: usize,
    /// The lookup's wall-clock budget: the hook's [`writfold_kb::hook::prompt::BUDGET`].
    lookup_budget: std::time::Duration,
    /// Calls the host already loaded owed skills for.
    satisfied: BTreeSet<String>,
    /// The invocation each profile spawn was prepared with, by the spawn's
    /// call: the profile and the invocation ID its report is bound to.
    pub(crate) invocations: BTreeMap<writfold_harness::id::CallId, (String, String)>,
    /// The profile each child was spawned with, by agent number (#725): a
    /// stop rule that names agent types judges a child's stop by it.
    children: BTreeMap<u32, String>,
    /// The same names, shared with the `kb` tool (#1714).
    pub names: crate::tools::Names,
    /// How long each consultation took, in microseconds, by site.
    pub timings: Vec<(Site, u128)>,
    /// What the session read and wrote, shared with `read` and `edit`;
    /// a read counts once its ledger line is written (#455).
    pub seen: crate::seen::Seen,
    pub(crate) attempts: attempts_site::Kept,
    /// The session's goal (#1600).
    pub goal: crate::goal::Shared,
    /// Shared live task manager so `goal_owed` sees running marked tasks (#1604).
    pub(crate) tasks_mgr: crate::tools::tasks::TaskManager,
}

/// Before anything of the session runs: the repositories the host may run
/// Git in are the ones here now, and a resumed session's are the ones its
/// record says (`writfold_runtime::git::host`).
fn repositories(ws: &Workspace, cwd: &Path, id: &str) -> Result<(), String> {
    let git_dir = ws.repo.as_ref().map(|repo| repo.git_dir.as_path());
    let record = git_dir.map(|dir| dir.join("writfold/host-git").join(id));
    let earlier = git_dir.is_some_and(|dir| crate::journal::path(dir, id).exists());
    writfold_runtime::git::host::open(record.as_deref(), &[&ws.root, cwd], earlier)
        .map_err(|why| format!("the session cannot start: its repositories: {why}"))
}

impl CorePolicy {
    /// Bind the KB, the session and the policy as it is now.
    pub fn open(kb: &Path, cwd: &Path, session: &str, clock: Option<i64>) -> Result<Self, String> {
        writfold_app::kb::judge_own_lines();
        let id = writfold_kb::seat::session_id(Some(session))
            .ok_or_else(|| format!("{session:?} is not a session ID"))?;
        let mut ws = writfold_kb::workspace::discover(Some(kb), cwd).map_err(|e| e.to_string())?;
        ws.seat.session = Some(id.clone());
        repositories(&ws, cwd, &id)?;
        let kb_tree = ws.repo.as_ref().map(|repo| repo.work_tree.clone());
        let mut roots = vec![ws.root.join(".writfold")];
        if let Some(tree) = writfold_kb::seat::tree_of(kb_tree.as_deref(), cwd) {
            roots.push(tree.join(".writfold"));
        }
        let pin = Pin::take(roots)?;
        let (_, problems) = writfold_kb::guard::rules::all(&ws.root, cwd);
        let readable = match problems.is_empty() {
            true => Fact::Met,
            false => Fact::Unmet,
        };
        if judge(readable, Posture::Deny, Basis::NoRules) != Decision::Pass {
            let files: Vec<&str> = problems.iter().map(|p| p.path.as_str()).collect();
            return Err(format!(
                "the session cannot start: the policy cannot be read ({}); next: writfold kb lint",
                files.join(", ")
            ));
        }
        // The children's trees are the project's, never the KB's: a tree
        // inside the KB is one no tool writes.
        let trees = crate::trees::Trees::of(cwd, &id);
        let skill = tools::Skill::of(&ws.root, cwd, &id, &trees);
        Ok(CorePolicy {
            ws,
            cwd: cwd.to_path_buf(),
            trees,
            home: std::env::var_os("HOME").map(PathBuf::from),
            session: id,
            pin,
            clock,
            refused: BTreeMap::new(),
            recorded: 0,
            skill,
            roots: Default::default(),
            required: Vec::new(),
            held: Default::default(),
            holdings: Default::default(),
            given: Vec::new(),
            run: None,
            started: false,
            reports_off: false,
            lookup: writfold_kb::hook::prompt::limit_from(
                std::env::var(LOOKUP_OPTION).ok().as_deref(),
            ),
            lookup_budget: writfold_kb::hook::prompt::BUDGET,
            satisfied: BTreeSet::new(),
            invocations: BTreeMap::new(),
            children: BTreeMap::new(),
            names: Default::default(),
            timings: Vec::new(),
            seen: crate::seen::Seen::default(),
            attempts: Default::default(),
            goal: Default::default(),
            tasks_mgr: Default::default(),
        })
    }

    /// Where `agent` works: its own tree when it has one, else the session's.
    pub(crate) fn cwd_of(&self, agent: u32) -> PathBuf {
        (self
            .trees
            .root(writfold_harness::id::AgentId(agent), &self.cwd))
        .unwrap_or_else(|_| self.cwd.clone())
    }

    /// A call at a site before it runs: Core's guard site, closed.
    fn pre_sited(&mut self, agent: u32, call: &Call) -> Verdict {
        if let Some(refused) = self.claim_refused(agent, call) {
            return refused;
        }
        let event = site_event::of(self, agent, call, None);
        let input = event.canonical();
        let cwd = self.cwd_of(agent);
        if call.kind == Kind::Shell {
            let from = writfold_kb::guard::after::ledger_len(&self.ws, &self.session);
            self.seen.shell_admitted(call.id, from);
        }
        let places = (cwd.as_path(), self.home.as_deref());
        let sited = guard_site::decide(&self.ws, &input, places, self.now(), Posture::Deny);
        let decided = combine(sited.decision, judge(Fact::Met, sited.posture, sited.basis));
        if decided == Decision::Pass {
            return match call.kind {
                Kind::Deliver => self.delivery_checked(call),
                Kind::Publish => self.publish_checked(call),
                Kind::Kb => self.kb_author_verdict(agent, call),
                _ => Verdict::pass(),
            };
        }
        match self.owed_skills(agent, call, &sited) {
            Some(skill_sites::Prereqd::Refused(verdict)) => return verdict,
            Some(skill_sites::Prereqd::Judge(rows)) => {
                let mut verdict = self.pre(agent, call);
                verdict.injected.extend(rows);
                return verdict;
            }
            None => {}
        }
        let key = format!(
            "{} {}\n{}",
            call.tool,
            call.subject,
            sited.reasons.join("\n")
        );
        let before = self.refused.get(&key).copied().unwrap_or(0);
        let shown = escalate(decided, refusal::kind(&sited), before, LIMIT);
        // Counted also once it is put to the operator: open still refuses it.
        if decided == Decision::Deny {
            self.refused.insert(key, before.saturating_add(1));
        }
        Verdict {
            decision: refusal::ruling(decided, shown),
            reason: refusal::reason(&sited),
            fix: Some(refusal::next(&sited)),
            injected: Vec::new(),
            record: None,
            parts: refusal::parts(
                &sited,
                u32::try_from(before).unwrap_or(u32::MAX).saturating_add(1),
            ),
        }
    }

    /// A call that returned: its ledger line, written before its result is
    /// released. A line that cannot be written withholds the result.
    fn post(&mut self, agent: u32, call: &Call, outcome: Option<&Outcome>) -> Verdict {
        let event = site_event::of(self, agent, call, outcome);
        let Some(path) = ledger::path(&self.ws, &self.session) else {
            return Verdict::deny(
                "the session ledger cannot be named: the KB is not under Git",
                "put the KB under Git (git init), then start a new session",
            );
        };
        let skill = site_event::skill_digest(call, outcome);
        let line = site_event::ledger_line(self, agent, &event, skill.clone(), outcome);
        match ledger::append(&path, &line) {
            Ok(()) => {
                self.recorded = self.recorded.saturating_add(1);
                let shown_record = self.names.next_record(agent);
                self.seen.recorded(call.id);
                self.shell_written(agent, call, outcome);
                let record = u64::try_from(self.recorded).unwrap_or(u64::MAX);
                // Host skill reloads (`post-compact`) are not model calls (#1588).
                if call.id != writfold_harness::id::CallId(u64::MAX) {
                    match agent {
                        0 => self
                            .goal
                            .returned(record, call, outcome, self.cwd_of(0) == self.cwd),
                        _ => self.goal.child_returned(record),
                    }
                }
                if let Some(done) =
                    outcome.filter(|done| call.kind == Kind::Skill && done.status == Status::Ok)
                {
                    // A cut is the main agent's: only its rows are kept.
                    if agent == 0 {
                        self.hold(call.subject.trim(), &done.text, skill);
                    }
                }
                Verdict::recorded(&format!("ledger:{}#{shown_record}", self.session))
            }
            Err(why) => Verdict::deny(
                &format!(
                    "the result was withheld: its ledger line was not written to {}: {why}",
                    path.display()
                ),
                "free the disk or fix the permissions of that file, then retry the call",
            ),
        }
    }

    /// The model wants to end its turn: the checkpoint draft, then Core's
    /// stop rules, asked afresh each time, so a rule that is unmet always
    /// refuses; the engine's `STOP_LIMIT` ends the turn `Unsettled`.
    fn stop(&mut self, agent: u32, said: Option<&str>) -> Verdict {
        let mut input = stop_input(&self.session, &self.cwd, said);
        // A child's stop is judged as the actor it is (#725); the checkpoint
        // draft is the main conversation's.
        if agent == 0 {
            if let Err(refused) = self.draft("stop", &input) {
                return refused;
            }
        } else {
            input.insert("agent_id".into(), Value::from(self.names.actor_of(agent)));
            if let Some(kind) = self.children.get(&agent) {
                input.insert("agent_type".into(), Value::from(kind.as_str()));
            }
        }
        match guard::stop_told(&self.ws, &input, &self.cwd, self.now()) {
            Ok((out, rows)) => {
                let value: Value = serde_json::from_str(&out.stdout).unwrap_or(Value::Null);
                if let Some(reason) = value["reason"]
                    .as_str()
                    .filter(|_| value["decision"] == "block")
                {
                    let fix = refusal::said_next(reason)
                        .unwrap_or_else(|| "meet what the reason names, then end the turn".into());
                    let shown = refusal::bounded(&refusal::enforced(reason), STOP_LIMIT);
                    let mut verdict = Verdict::deny(&shown, &fix);
                    refusal::stopped(&rows, &self.cwd, &mut verdict);
                    self.goal_too(agent, &mut verdict);
                    return verdict;
                }
                let mut verdict = Verdict::pass();
                if let Some(text) = value["hookSpecificOutput"]["additionalContext"].as_str() {
                    verdict.injected.push(writfold_harness::site::Injection {
                        source: "stop".into(),
                        text: text.to_owned(),
                        required: false,
                    });
                }
                self.goal_owed(agent, verdict)
            }
            Err(why) => Verdict::deny(
                &format!("the stop rules could not be read: {why}; an undecided site never passes"),
                "writfold kb lint",
            ),
        }
    }

    /// Core's checkpoint draft for `event`; a draft that cannot be written
    /// refuses. A draft is never a checkpoint: `kb checkpoint` decides.
    fn draft(&self, event: &str, input: &Map<String, Value>) -> Result<(), Verdict> {
        writfold_kb::hook::draft(event, &self.ws, input, &self.cwd, self.now())
            .map(|_| ())
            .map_err(|why| {
                Verdict::deny(
                    &format!("the checkpoint draft was not written at {event}: {why}"),
                    "put the KB under Git (git init) and free its Git directory",
                )
            })
    }

    /// The context is about to be cut: the ledger's cut and the draft.
    fn pre_compact(&mut self) -> Verdict {
        let input = event_input(
            "PreCompact",
            &self.session,
            &self.cwd,
            &[("trigger", "auto")],
        );
        if let Some(why) = ledger::cut_at_compact(&self.ws, &input, self.now()) {
            return Verdict::deny(
                &format!("the session ledger was not cut before the context cut: {why}"),
                "free the disk or fix the permissions of the KB's Git directory",
            );
        }
        match self.draft("pre-compact", &input) {
            Ok(()) => Verdict::pass(),
            Err(refused) => refused,
        }
    }

    /// The session ends: the draft records why. `how` is the main turn's
    /// end, when the host knows it.
    #[cfg(test)]
    pub fn end(&mut self, how: Option<Ended>) -> Verdict {
        self.end_as(writfold_harness::engine::ended_word(how))
    }

    /// The same, in the engine's own word for it.
    fn end_as(&mut self, reason: &str) -> Verdict {
        let input = event_input(
            "SessionEnd",
            &self.session,
            &self.cwd,
            &[("reason", reason)],
        );
        match self.draft("session-end", &input) {
            Ok(()) => Verdict::pass(),
            Err(refused) => refused,
        }
    }
}

impl Policy for CorePolicy {
    /// What the stop rules find unmet now, as the stop site would say it
    /// (its next step), read only: no block is spent, no draft written.
    fn owes(&mut self, agent: AgentId) -> Option<Option<String>> {
        self.owed(agent)
    }

    fn met_for(&mut self, agent: AgentId, call: &Call) -> Option<bool> {
        self.call_met(agent, call)
    }

    fn mode(&mut self, shown: &writfold_harness::event::ModeShown) {
        self.attempts.open = shown.mode == writfold_harness::event::Mode::Open;
    }
    fn handed_over(&mut self, active: bool) {
        self.goal.set_handed_over(active);
    }
    fn rewound(&mut self, agent: AgentId, keep: usize) {
        skill_sites::rewind_ledger(self, agent, keep);
    }
    fn started(&mut self, agent: AgentId, kind: &str) {
        self.children.insert(agent.0, kind.to_owned());
        self.names.started(agent, kind);
        self.credit_given(agent.0);
        self.leave_site("subagent-start");
    }
    fn addressed(&mut self, agent: AgentId, _parent: Option<AgentId>, address: &str) {
        self.names.addressed(agent, address);
    }
    fn way_out(&mut self, _agent: AgentId, call: &Call) -> Option<Question> {
        self.attempts_way_out(call)
    }
    fn after(&mut self, _agent: AgentId, call: &Call) -> Option<Question> {
        self.roots.ask_about(call.id)
    }
    fn settle(&mut self, about: &str, label: &str) -> String {
        (self.roots.answer(about, label)).unwrap_or_else(|| self.attempts_settle(about, label))
    }
    fn loaded(&mut self, agent: AgentId, skill: &str) -> Result<(), String> {
        self.record_load(agent.0, skill)
    }

    fn consult(&mut self, asked: Asked<'_>) -> Verdict {
        let started = Instant::now();
        let verdict = match self.pinned() {
            Err(refused) => refused,
            Ok(()) => match (asked.site, asked.call) {
                (Site::SubagentReturn, Some(call)) => {
                    self.returned(asked.agent.0, call, asked.outcome, asked.said)
                }
                (Site::PostTool, Some(call)) => self.post(asked.agent.0, call, asked.outcome),
                (Site::Stop, _) => self.stop(asked.agent.0, asked.said),
                (Site::PreCompact, _) => self.pre_compact(),
                (Site::SessionStart, _) => self.start(),
                (Site::SessionEnd, _) => self.end_as(asked.said.unwrap_or("other")),
                (Site::PromptSubmit, _) => self.prompt_noted(asked.agent.0, asked.said),
                (Site::ModelRequest, _) => self.model_request(asked.said),
                (Site::PostCompact, _) => self.compacted(),
                (Site::SkillLoad, Some(call)) => self.skill_load(asked.agent.0, call),
                (Site::SubagentStart, Some(call)) => self.subagent_start(asked.agent.0, call),
                (Site::MailSend | Site::MailDeliver, None) => {
                    mail_site::decide(self, asked.agent.0, asked.site)
                }
                (_, Some(call)) => self.pre(asked.agent.0, call),
                (_, None) => Verdict::pass(),
            },
        };
        self.leave_mark(&asked, &verdict);
        self.timings
            .push((asked.site, started.elapsed().as_micros()));
        verdict
    }
}

mod attempts_site;
mod author_site;
mod bind_site;
mod deliver_site;
pub(crate) mod edit_read;
mod goal_site;
mod holdings;
mod instructions_site;
mod mail_site;
mod marks;
mod prompt_site;
mod request_site;
mod shell_site;
mod skill_sites;
mod spawn_site;
mod stands;
mod stop_input;
#[cfg(test)]
mod tests;
