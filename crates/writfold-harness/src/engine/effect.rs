//! What a call does, for the grants (#478), and the site that judges it.
use super::Engine;
use crate::tool::Rights;
use crate::{
    id::AgentId,
    site::{Site, Verdict},
    tool::{Call, Kind},
};
use writfold_core::{
    guard::Decision,
    native::grants::{self, Class, Effect, Verb},
};

/// The site that judges a call before it runs.
pub(super) fn gate(call: &crate::tool::Call) -> Site {
    // A commit or a push typed into `run` is judged where a publish is.
    if crate::standings::reaches(call).contains(&crate::standings::Reach::Publish) {
        return Site::Publish;
    }
    match call.kind {
        Kind::Skill => Site::SkillLoad,
        Kind::Spawn => Site::SubagentStart,
        Kind::Mail => Site::MailSend,
        Kind::Deliver => Site::Deliver,
        Kind::Publish => Site::Publish,
        Kind::Read
        | Kind::Write
        | Kind::Shell
        | Kind::Kb
        | Kind::Ask
        | Kind::Web
        | Kind::Report => Site::PreTool,
    }
}

/// What a call does, for the grants: its kind's effect and, for `kb`, its
/// verb's (the host's reading of a verb line; the kernel's is `effect_of`).
pub(crate) fn of(call: &Call) -> Effect {
    // A web fetch is a network effect, held only by an agent whose profile
    // lists it (#677); the host's reading, the grants' kernel is `allows`.
    if call.kind == Kind::Web {
        return Effect::Network;
    }
    // A draft is the host's file outside the work tree: whoever may read may
    // report what they read (#889).
    if call.kind == Kind::Report {
        return Effect::Read;
    }
    let class = match call.kind {
        Kind::Read => Class::Read,
        Kind::Write => Class::Write,
        Kind::Shell => Class::Shell,
        Kind::Kb => Class::Kb,
        Kind::Skill => Class::Skill,
        Kind::Spawn => Class::Spawn,
        Kind::Mail => Class::Mail,
        Kind::Ask => Class::Ask,
        Kind::Deliver => Class::Deliver,
        Kind::Publish => Class::Publish,
        Kind::Web => Class::Ask,
        Kind::Report => Class::Read,
    };
    // The `kb` tool drops quotes from its words, so they are dropped here.
    let first = call.subject.split_whitespace().next();
    let verb = match first.map(|word| word.replace(['"', '\''], "")).as_deref() {
        Some("gate") => Verb::Gate,
        Some("plan" | "checkpoint") => Verb::Plan,
        _ => Verb::Read,
    };
    grants::effect_of(class, verb)
}

/// Whether a `kb` line only looks at gates or a plan. A program's sitting
/// holds neither grant, and these are among the verbs that read (#1074); the
/// tool judges the parsed verb again, so a line read wrongly here still
/// changes nothing.
fn looks(call: &Call) -> bool {
    let mut words = (call.subject.split_whitespace()).map(|word| word.replace(['"', '\''], ""));
    call.kind == Kind::Kb
        && matches!(
            (words.next().as_deref(), words.next().as_deref()),
            (Some("gate"), Some("status" | "lines")) | (Some("plan"), Some("status" | "compare"))
        )
}

/// Why a change is refused in a sitting a program started without `--write`
/// (#1074), and the next step: none.
pub const READ_ONLY: &str = "this sitting was started read-only";
pub const READ_ONLY_NEXT: &str = "none in this sitting";

/// What a program's sitting asks for, as a spawn asks for a child: it reads,
/// runs what does not write, uses the reading verbs, skills and `ask`; with
/// `write` it also changes the work tree. It never spawns, mails, runs a
/// gate or writes the plan. The network keeps its standing.
fn program_asks(write: bool) -> grants::Grants {
    grants::Grants {
        write,
        deliver: write,
        publish: write,
        commit: write,
        gate: false,
        plan: false,
        spawn: false,
        mail: false,
        ..super::ROOT_GRANTS
    }
}

/// Whether a call asks to change something: an edit, or a command that
/// writes or leaves the sandbox.
fn changes(call: &Call) -> bool {
    match call.kind {
        Kind::Write => true,
        Kind::Shell => crate::standings::changes(call),
        Kind::Read
        | Kind::Kb
        | Kind::Skill
        | Kind::Spawn
        | Kind::Mail
        | Kind::Deliver
        | Kind::Publish
        | Kind::Web
        | Kind::Ask
        | Kind::Report => false,
    }
}

impl Engine {
    /// The main agent's grants for the sitting that is configured. They are
    /// made from the root's each time, so nothing is left from an earlier
    /// sitting; an unchanged configuration leaves what was lent.
    pub(super) fn sit(&mut self, program_write: Option<bool>) {
        if program_write == self.program_write {
            return;
        }
        self.program_write = program_write;
        let held = match program_write {
            None => Some(super::ROOT_GRANTS),
            Some(write) => grants::child(super::ROOT_GRANTS, program_asks(write)),
        };
        if let Some(main) = self.agents.get_mut(&AgentId::MAIN) {
            main.grants = held.unwrap_or(super::NO_GRANTS);
            main.askable = main.grants;
        }
    }

    /// A site's verdict on the call at `pos`, bounded by what its agent
    /// holds (`call_within_grants`); `None` when the grants change nothing.
    pub(super) fn narrowed(
        &self,
        agent: AgentId,
        pos: usize,
        verdict: &Verdict,
    ) -> Option<Verdict> {
        let held = self.agents.get(&agent)?.calls.get(pos)?;
        let effect = match self.program_write.is_some() && looks(&held.call) {
            true => Effect::Kb,
            false => of(&held.call),
        };
        let denied = |reason: String, fix: Option<String>| Verdict {
            decision: Decision::Deny,
            reason,
            fix,
            parts: None,
            ..verdict.clone()
        };
        if verdict.decision == Decision::Deny {
            return None;
        }
        // Said first: it names what the caller can do.
        if self.program_write == Some(false) && changes(&held.call) {
            let next = Some(READ_ONLY_NEXT.to_owned());
            return Some(denied(READ_ONLY.to_owned(), next));
        }
        let decision = grants::within(verdict.decision, self.held_for(agent, effect), effect);
        (decision != verdict.decision)
            .then(|| denied(format!("{effect:?} is not granted to this agent"), None))
    }

    /// What `agent` holds for a call of `effect`: its grants, with write
    /// held only while its tree allows it (`fleet::writes`, #526).
    pub(super) fn held_for(&self, agent: AgentId, effect: Effect) -> grants::Grants {
        let mut held = self
            .agents
            .get(&agent)
            .map_or(super::NO_GRANTS, |state| state.grants);
        if effect == Effect::Write {
            held.write = self.may_write(agent);
        }
        held
    }

    /// The rights of the call at `pos` as `agent` holds them now.
    pub(super) fn rights_at(&self, agent: AgentId, pos: usize) -> Rights {
        let held = self
            .agents
            .get(&agent)
            .and_then(|state| state.calls.get(pos));
        Rights {
            held: self.held_for(agent, Effect::Write),
            answered: held.is_some_and(|held| held.answered),
        }
    }
}
