//! Where a child ran and what it was granted, and a child that cannot write
//! told to stop (#1585).
use super::{Agent, Engine};
use crate::id::AgentId;
use crate::standings::{Reach, Standing};
use crate::tool::Kind;
use writfold_core::native::{approval::Mode, authority::Act, budget, grants};

impl Engine {
    /// The line of a child that ends: asked while it still holds its grants.
    /// Its commands run with no sandbox only in open, holding every right.
    pub(super) fn placed(&self, agent: AgentId) -> String {
        let Some(state) = self.agents.get(&agent) else {
            return String::new();
        };
        let open = self.mode() == Mode::Open && !self.open_kept() && self.off_elsewhere().is_none();
        let place = match open && self.lacks(agent).is_empty() {
            true => "ran as you do",
            false => "ran in the sandbox",
        };
        let budget = state.budget;
        let used = budget
            .granted
            .saturating_sub(budget.fuel.saturating_add(budget.reserved));
        let asked = (state.asked.filter(|asked| *asked != budget.granted))
            .map_or_else(String::new, |asked| format!(" (asked {asked})"));
        format!("{place} · requests {used} of {}{asked}", budget.granted)
    }

    /// The next step of a refused call, where it is the second write in a
    /// row of a child that cannot write and has written nothing: to stop.
    pub(super) fn stop_writing(&mut self, agent: AgentId, kind: Kind) -> Option<String> {
        let off = self.standings.declared(Reach::Change) == Standing::Off;
        if kind != Kind::Write || (self.may_write(agent) && !off) {
            return None;
        }
        let state = self.agents.get_mut(&agent)?;
        let child = state.parent.is_some();
        (child && state.refused_write())
            .then(|| "every write so far was refused: end, and report what you need".to_owned())
    }
}

impl Engine {
    /// A child's turn ended: its unspent requests go back to whoever owns its
    /// turn (`budget_owner`), once (`refund_once`), and so do the shared-tree
    /// write and `Act::Plan` if lent for the turn (`RestHoldsNothingLent`,
    /// #1839, #1840). All lent rights return BEFORE the child rests.
    pub(super) fn give_back(&mut self, agent: AgentId, fallback_owner: AgentId) {
        let Some(own) = self.agents.get(&agent) else {
            return;
        };
        let (kid, kid_plan, lent_write, budget_owner, spawner) = (
            own.budget,
            own.holds(Act::Plan),
            own.life.lent_write_for_turn,
            own.life.budget_owner.unwrap_or(fallback_owner),
            own.life.spawner.unwrap_or(fallback_owner),
        );
        // The shared tree's write, if the child held it, returns to the lender.
        if self.writer == Some(agent) {
            self.writer = Some(spawner);
        }
        if let Some(owner) = self.agents.get_mut(&budget_owner) {
            let (back, closed, _) = budget::refund(owner.budget, kid);
            owner.budget = back;
            if let Some(own) = self.agents.get_mut(&agent) {
                own.budget = closed;
            }
        }
        if let Some(lender) = self.agents.get_mut(&spawner)
            && grants::give_back(lender.holds(Act::Plan), kid_plan)
        {
            lender.give_act(Act::Plan);
            lender.life.lent_plan = false;
        }
        if let Some(own) = self.agents.get_mut(&agent) {
            own.drop_act(Act::Plan);
            if lent_write {
                own.drop_act(Act::Write);
            }
            own.life.lent_write_for_turn = false;
            own.life.lent_plan_for_turn = false;
        }
    }
}

/// Whether `parent` has hit the live-children or unclosed-children cap (#1839).
pub(super) fn spawn_cap_refusal(engine: &Engine, parent: AgentId) -> Option<String> {
    if super::lifecycle::working_children_in_session(engine) >= usize::from(engine.limits.live) {
        let word = match engine.limits.live {
            8 => "eight children work; wait for one".to_owned(),
            other => format!("{other} children work; wait for one"),
        };
        return Some(format!("not started: {word}"));
    }
    let unclosed = super::lifecycle::unclosed_children_of(engine, parent);
    if unclosed.len() >= usize::from(engine.limits.live) {
        let example = unclosed
            .first()
            .and_then(|id| engine.agents.get(id))
            .map_or("NAME", |s| s.address.as_str());
        return Some(format!(
            "not started: {} children are open; close one first: stop {example}",
            unclosed.len()
        ));
    }
    None
}

/// Parse one non-string, non-list JSON field in `spawn` options.
pub(super) fn apply_scalar_opt(
    key: &str,
    word: &str,
    opts: &mut super::spawn_args::Options,
    write: &mut Option<bool>,
) -> bool {
    match (key, word) {
        ("write", "true") => *write = Some(true),
        ("write", "false") => *write = Some(false),
        ("background", "true") => opts.background = true,
        ("background", "false") => opts.background = false,
        ("bound", "true") => opts.bound = true,
        ("bound", "false") => opts.bound = false,
        (_, "true" | "false" | "null") => {}
        ("requests", count) if count.parse::<u64>().is_ok() => opts.requests = count.parse().ok(),
        ("seconds", count) if count.parse::<u64>().is_ok() => opts.seconds = count.parse().ok(),
        ("max_calls", count) if count.parse::<u64>().is_ok() => opts.max_calls = count.parse().ok(),
        _ => return false,
    }
    true
}

/// The parent learns where its child can be reached, and what it may ask.
pub(super) fn tell_parent(
    engine: &mut Engine,
    call: &crate::tool::Call,
    child: AgentId,
    given: &str,
) {
    let address = engine.agents.get(&child).map(|state| state.address.clone());
    let asked = &call.subject;
    let called = super::spawn_args::plain(asked);
    let named = match called == *asked {
        true => called,
        false => format!("{called} (asked for as {asked:?})"),
    };
    if let (Some(address), Some(parent)) = (address, engine.agents.get_mut(&call.agent)) {
        parent.released.push(crate::event::Released::Note {
            source: "spawn".to_owned(),
            text: format!("{named} is at address {address}; {given}"),
        });
    }
}

/// Update parent's budget and lent-plan flag when admitting a spawn.
pub(super) fn charge_parent_for_spawn(
    engine: &mut Engine,
    parent_id: AgentId,
    left: budget::Budget,
    lent_plan: bool,
) {
    if let Some(parent) = engine.agents.get_mut(&parent_id) {
        parent.budget = left;
        if lent_plan {
            parent.drop_act(Act::Plan);
            parent.life.lent_plan = true;
        }
    }
}

/// Acts offered in the tool list for a newly spawned child (#1066, #1843).
pub(super) fn offered_acts(has_profile: bool, held: &[Act], askable: &[Act]) -> Vec<Act> {
    if has_profile {
        crate::profile::ALL_ACTS
            .into_iter()
            .filter(|act| held.contains(act) || askable.contains(act))
            .collect()
    } else {
        let plain_set: &[Act] = if held.contains(&Act::Write) {
            &[
                Act::Read,
                Act::Kb,
                Act::Skill,
                Act::Mail,
                Act::Write,
                Act::Run,
            ]
        } else {
            &[Act::Read, Act::Kb, Act::Skill, Act::Mail]
        };
        crate::profile::ALL_ACTS
            .into_iter()
            .filter(|act| (plain_set.contains(act) && held.contains(act)) || askable.contains(act))
            .collect()
    }
}

impl Agent {
    /// Whether this refusal is the second of its writes, none having run.
    fn refused_write(&mut self) -> bool {
        self.unwritten = self.unwritten.saturating_add(1);
        self.unwritten == 2
    }

    /// A write ran: it is never said that every one was refused.
    pub(super) fn wrote(&mut self, kind: Kind) {
        if kind == Kind::Write {
            self.unwritten = u8::MAX;
        }
    }
}
