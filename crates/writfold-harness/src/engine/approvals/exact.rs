//! The session yes to a command with no sandbox (#1351): that very command,
//! from the same place, with the same network and the same folders shown.
//! Core's proved `authority::again` says whether a later call is it.
use super::web_cover::session_words;
use super::{super::questions::argv, folders::components};
use crate::engine::ask::{Approval, MIN_WORDS};
use crate::event::Command;
use crate::{engine::Engine, tool::Call, wants::numbers};
use writfold_core::native::approval::Reach;
use writfold_core::native::authority::{self, Act, At, Bind, Effect, Far, Run};

/// The call's run as its box shows it; `None` when its command is not one
/// plain argv, which has no session yes.
fn shown_run(call: &Call) -> Option<Run> {
    let words = argv(call)?;
    Some(Run {
        words: numbers(&words),
        // Each agent works in a folder of its own.
        folder: numbers(&[format!("agent {}", call.agent.0)]),
        network: call.net,
        binds: (call.shows.iter())
            .map(|shown| Bind {
                path: components(&shown.path),
                write: shown.write,
            })
            .collect(),
    })
}

/// A guarded push or publish: no yes for the session answers one (#1351).
pub(in crate::engine) fn guarded_send(effect: &Effect) -> bool {
    let far = authority::far(effect.act, effect.at);
    matches!(effect.act, Act::Push | Act::Publish)
        && authority::rank(far) > authority::rank(Far::Beyond)
}

impl Engine {
    /// Whether a session yes was given to this very run.
    pub(in crate::engine) fn run_covered(&self, call: &Call) -> bool {
        let Some(now) = shown_run(call) else {
            return false;
        };
        let free = Effect {
            act: Act::Run,
            at: At::Guarded,
            name: Vec::new(),
            call: call.id.0,
        };
        (self.approvals.iter())
            .filter_map(|held| Some((held.id, held.run.as_ref()?)))
            .any(|(id, shown)| authority::again(id, shown, &now, &free).is_some())
    }

    /// Record a session approval: for the network, of the leading words of
    /// the call's command; with no sandbox, of this very run. A command
    /// that is not one plain argv, or has fewer words than a prefix needs,
    /// is allowed this once only.
    pub(in crate::engine) fn remember(
        &mut self,
        call: &Call,
        words: usize,
        out: &mut Vec<Command>,
    ) {
        let (Some(all), Some(reach)) = (session_words(call), self.held_reach(call)) else {
            return;
        };
        let run = match reach {
            Reach::Outside => match shown_run(call) {
                Some(run) => Some(run),
                None => return,
            },
            Reach::Network => None,
        };
        let take = match run {
            Some(_) => all.len(),
            None if all.len() < MIN_WORDS => return,
            None => words.clamp(MIN_WORDS, all.len()),
        };
        let prefix: Vec<String> = all.into_iter().take(take).collect();
        self.next_approval = self.next_approval.saturating_add(1);
        self.approvals.push(Approval {
            id: self.next_approval,
            reach,
            words: prefix,
            digest: self.digest.of(call),
            run,
        });
        self.show_approvals(out);
    }
}
