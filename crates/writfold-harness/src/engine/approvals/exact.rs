//! The session yes to a command with no sandbox (#1351): that very command,
//! from the same place, with the same network and the same folders shown.
//! Core's proved `authority::again` says whether a later call is it.
use super::{super::questions::argv, folders::components};
use super::{
    held::{Form, asked},
    web_cover::{WEB_WORD, session_words},
};
use crate::engine::ask::MIN_WORDS;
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
        self.answers.iter().any(|held| match &held.form {
            Form::Run { run, .. } => authority::again(held.id, run, &now, &free).is_some(),
            Form::Words(_)
            | Form::Origin(_)
            | Form::Folders(_)
            | Form::Branch { .. }
            | Form::Network => false,
        })
    }

    /// Record a session approval: for a page, of its origin; for the
    /// network, of the leading words of the call's command; with no
    /// sandbox, of this very run. A command that is not one plain argv, or
    /// has fewer words than a prefix needs, is allowed this once only.
    pub(in crate::engine) fn remember(
        &mut self,
        call: &Call,
        words: usize,
        out: &mut Vec<Command>,
    ) {
        let (Some(all), Some(reach)) = (session_words(call), self.held_reach(call)) else {
            return;
        };
        let digest = self.digest.of(call);
        if let [web, origin] = all.as_slice()
            && web == WEB_WORD
        {
            let page = asked(Act::Fetch, At::Beyond, Self::one_name(origin));
            self.hold(Form::Origin(origin.clone()), &[(page, 1)], digest, out);
            return;
        }
        match reach {
            Reach::Outside => {
                let Some(run) = shown_run(call) else {
                    return;
                };
                self.hold(Form::Run { words: all, run }, &[], digest, out);
            }
            Reach::Network if all.len() < MIN_WORDS => {}
            Reach::Network => {
                let take = words.clamp(MIN_WORDS, all.len());
                let command = asked(Act::Reach, At::Beyond, numbers(&all));
                let prefix = all.into_iter().take(take).collect();
                self.hold(Form::Words(prefix), &[(command, take)], digest, out);
            }
        }
    }
}
