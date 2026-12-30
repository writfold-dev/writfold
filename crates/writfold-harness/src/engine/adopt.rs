//! `adopt AGENT` (#526): a write call, judged at pre-tool like any other,
//! that applies a child's sealed commit to its parent's tree. Whether the
//! caller may take it is the proved `native::fleet::taking`: only the
//! child's parent, only a child that worked in a tree of its own, only once
//! that child ended and its tree was sealed. What is left to the Git facts
//! (the base is still an ancestor, no path changed since, not adopted
//! before) is the edge's, which asks the same kernel (`fleet::adopt`).
use super::{
    Engine, Tree,
    agents::{Permit, report},
    lifecycle::{AgentState, close_agent},
};
use crate::{
    event::Command,
    id::AgentId,
    tool::{Call, Status},
};
use writfold_core::native::fleet::{self, Adopt, Taking};

impl Engine {
    /// The call `adopt ADDRESS`: refuse it with the reason, close a resting
    /// child first (sealing its own tree before applying, #1839), or hand it
    /// to the edge with the child named by number in its arguments.
    pub(crate) fn adopt(&mut self, call: &Call, out: &mut Vec<Command>) {
        let found = self.at_address(&call.subject);
        // Old journals selected the first match. Only a replay (which never
        // runs a command) may reconstruct that call and its recorded result.
        if found.len() > 1 && !(self.replaying && self.former_addresses) {
            let text = format!("adopt: {} names more than one agent", call.subject);
            return self.returned(call.id, report(Status::Error, text), out);
        }
        let Some((child, state)) = found.into_iter().next() else {
            let text = format!("adopt: no agent is at address {}", call.subject);
            return self.returned(call.id, report(Status::Error, text), out);
        };
        let theirs = state.parent.is_some_and(|(parent, _)| parent == call.agent);
        let own = matches!(state.tree, Tree::Own(_));
        let resting = state.life.state == AgentState::Resting;
        let closed_sealed = state.finished && state.life.sealed.is_some();
        // A resting child with its own tree is closed and sealed first (#1839);
        // `fleet::taking` still decides whether the caller may take it.
        let ended_for_check = closed_sealed || resting;
        let why = match fleet::taking((theirs, own, ended_for_check), (false, true, true)) {
            Taking::Take(Adopt::Apply) => None,
            Taking::Take(_) => Some("it cannot be applied"),
            Taking::NotTheirs => Some("only the agent that spawned a child may take its work"),
            Taking::NoTree => Some("it worked in the shared tree: there is nothing to adopt"),
            Taking::Running => Some("it has not ended; adopt after its report returns"),
        };
        if let Some(why) = why {
            let text = format!("adopt: {} is not adopted: {why}", call.subject);
            return self.returned(call.id, report(Status::Error, text), out);
        }
        if resting {
            if let Some(s) = self.agents.get_mut(&child) {
                s.life.pending_adopt = Some((call.agent, call.clone()));
            }
            close_agent(self, child, out);
            // If tree was already sealed, dispatch now; otherwise `sealed()` will.
            let already_sealed = self
                .agents
                .get(&child)
                .is_some_and(|s| s.life.sealed.is_some());
            if already_sealed {
                if let Some(s) = self.agents.get_mut(&child) {
                    s.life.pending_adopt = None;
                }
                self.dispatch_adopt(child, call, out);
            }
            return;
        }
        self.dispatch_adopt(child, call, out);
    }

    pub(in crate::engine) fn dispatch_adopt(
        &mut self,
        child: AgentId,
        call: &Call,
        out: &mut Vec<Command>,
    ) {
        let mut named = call.clone();
        named.args = child.0.to_string();
        let allowed = self.allowed_for(&named, false);
        self.count_unasked(&allowed);
        out.push(Command::Dispatch {
            permit: Permit::of(named, allowed),
        });
    }
}
