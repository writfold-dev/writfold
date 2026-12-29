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
    /// A child ended: its unspent requests go back to its parent, once
    /// (`refund_once`), and so does the plan effect if it was lent
    /// (`one_plan_writer`); the child's own copy is spent with its end.
    pub(super) fn give_back(&mut self, agent: AgentId, parent_id: AgentId) {
        let Some(own) = self.agents.get(&agent) else {
            return;
        };
        let (kid, kid_plan) = (own.budget, own.holds(Act::Plan));
        // The shared tree's write, if the child held it, returns to the
        // parent it was lent by.
        if self.writer == Some(agent) {
            self.writer = Some(parent_id);
        }
        let Some(parent) = self.agents.get_mut(&parent_id) else {
            return;
        };
        let (back, closed, _) = budget::refund(parent.budget, kid);
        parent.budget = back;
        if grants::give_back(parent.holds(Act::Plan), kid_plan) {
            parent.give_act(Act::Plan);
            parent.lent_plan = false;
        }
        if let Some(own) = self.agents.get_mut(&agent) {
            own.budget = closed;
            own.drop_act(Act::Plan);
        }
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
