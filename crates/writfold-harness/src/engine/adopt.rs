//! `adopt AGENT` (#526): a write call, judged at pre-tool like any other,
//! that applies a child's sealed commit to its parent's tree. Whether the
//! caller may take it is the proved `native::fleet::taking`: only the
//! child's parent, only a child that worked in a tree of its own, only once
//! that child ended and its tree was sealed. What is left to the Git facts
//! (the base is still an ancestor, no path changed since, not adopted
//! before) is the edge's, which asks the same kernel (`fleet::adopt`).
use super::{Engine, Tree, agents::Permit, agents::report};
use crate::tool::Allowed;
use crate::{
    event::Command,
    tool::{Call, Status},
};
use writfold_core::native::fleet::{self, Adopt, Taking};
use writfold_core::native::grants::Effect;

impl Engine {
    /// The call `adopt ADDRESS`: refuse it with the reason, or hand it to
    /// the edge with the child named by number in its arguments.
    pub(crate) fn adopt(&mut self, call: &Call, out: &mut Vec<Command>) {
        let found = self
            .agents
            .iter()
            .find(|(_, state)| state.address == call.subject);
        let Some((child, state)) = found else {
            let text = format!("adopt: no agent is at address {}", call.subject);
            return self.returned(call.id, report(Status::Error, text), out);
        };
        let theirs = state.parent.is_some_and(|(parent, _)| parent == call.agent);
        let own = matches!(state.tree, Tree::Own(_));
        let ended = state.finished && state.sealed.is_some();
        let child = *child;
        // The Git facts are not known here: assume the best, so what is
        // refused here is refused for the caller and the child's state.
        let why = match fleet::taking((theirs, own, ended), (false, true, true)) {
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
        let mut named = call.clone();
        named.args = child.0.to_string();
        let allowed = Allowed {
            held: Vec::new(),
            dropped: Vec::new(),
            agent: self.held_for(named.agent, Effect::Write),
            answered: false,
            open: false,
        };
        out.push(Command::Dispatch {
            permit: Permit::of(named, allowed),
        });
    }
}
