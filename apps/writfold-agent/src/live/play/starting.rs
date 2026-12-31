//! A session that is still starting (#927). The policy's start site reads
//! the state of the work tree, which can take long. Until it has answered
//! the status says so, and a prompt that is sent stands over the input
//! instead of vanishing into a worker that does not listen yet.
use super::{Live, Msg, Present, Step, Table, Where, act, tell};
use crate::present::Bringing;
use std::sync::atomic::Ordering;
use writfold_harness::{event::Event, id::AgentId};
use writfold_harness_view::{clock::Cause, scene::Scene};

/// A start shorter than this is not worth a word.
const SHORT_MS: u64 = 400;

pub(super) const REFUSED: &str = "the session is still starting; try again in a moment";

/// Whether the session has started, as this loop last looked.
#[derive(Default)]
pub(super) struct Starting {
    over: bool,
    /// What each waiting prompt brings (#1043, #1669), in their order.
    brings: Vec<Bringing>,
}

/// What a prompt brings, as it goes before the prompt.
fn before(brings: Bringing) -> impl Iterator<Item = Msg> {
    let skills = Some(brings.skills).filter(|skills| !skills.is_empty());
    (skills.map(Msg::Named).into_iter()).chain(brings.attach.map(Msg::Event))
}

impl Starting {
    pub(super) fn poll(
        &mut self,
        (present, scene): (&mut Present, &mut Scene),
        live: &Live,
        now_ms: u64,
    ) {
        if self.over {
            return;
        }
        // A resumed session may go on with a turn before it is quiet.
        self.over = live.up.load(Ordering::SeqCst) || scene.working(AgentId::MAIN);
        if !self.over {
            if now_ms >= SHORT_MS && !scene.starting {
                scene.starting = true;
                present.clock.mark(Cause::Stream);
            }
            return;
        }
        if scene.starting {
            scene.starting = false;
            present.forget_turn();
        }
        for msg in self.queued(std::mem::take(&mut scene.waiting)) {
            tell(live, msg);
        }
        present.clock.mark(Cause::Stream);
    }

    /// When the start has taken long enough for a word.
    pub(super) fn due(&self, scene: &Scene) -> Option<u64> {
        (!self.over && !scene.starting).then_some(SHORT_MS)
    }

    /// The waiting prompts as they are sent, each after what it brings.
    fn queued(
        &mut self,
        waiting: Vec<(String, Vec<writfold_harness::event::PasteBlock>)>,
    ) -> Vec<Msg> {
        let mut brings = std::mem::take(&mut self.brings).into_iter();
        let agent = AgentId::MAIN;
        (waiting.into_iter())
            .flat_map(|(text, blocks)| {
                let b = brings.next().unwrap_or_default();
                let blocks = if blocks.is_empty() {
                    b.blocks.clone()
                } else {
                    blocks
                };
                let first = before(b);
                first.chain([Msg::Event(Event::Prompt {
                    agent,
                    text,
                    blocks,
                })])
            })
            .collect()
    }

    /// The step, or none when it was the start's to take: a prompt waits
    /// here, in sight, and can be taken back.
    pub(super) fn take(
        &mut self,
        step: Step,
        (present, scene): (&mut Present, &mut Scene),
    ) -> Option<Step> {
        match step {
            Step::Submit(text) if !self.over => {
                let bringing = present.attaching(&text);
                let blocks = bringing.blocks.clone();
                self.brings.push(bringing);
                scene.waiting.push((text, blocks));
            }
            Step::TakeBack if !self.over => {
                let items = std::mem::take(&mut scene.waiting);
                self.brings.clear();
                scene.given_back =
                    (!items.is_empty()).then(|| writfold_harness::event::join_prompts(&items));
            }
            step => return Some(step),
        }
        present.clock.mark(Cause::Input);
        None
    }
}

impl Table<'_> {
    /// What the first rows of a session say (#913).
    pub(super) fn opening(
        &mut self,
        present: &Present,
        (live, at): (&Live, &Where),
    ) -> writfold_harness_view::scene::Opening {
        let resumed = live.facts.stands.resumed;
        writfold_harness_view::scene::Opening {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            // An earlier session's own choice is in its journal and is told
            // a moment later.
            model: match resumed {
                true => String::new(),
                false => present.models.used.id.clone(),
            },
            plan: self.source.plan(),
            signed_out: !self.replayed && self.source.signed_out(),
            folder: crate::instructions::shown(&at.cwd, std::env::home_dir().as_deref()),
            branch: crate::start::branch(&at.cwd),
            not_repo: crate::start::top_level(&at.cwd).is_none(),
            no_kb: false,
            kb_line: None,
            resumed: resumed.then(|| at.session.clone()),
            left: self.before.take(),
            hints: present.how.tips,
        }
    }
}

/// Send what a step asks of the engine, with what its prompt brings first.
pub(super) fn send_on(
    step: Step,
    (present, live, scene): (&mut Present, &Live, &Scene),
    now_ms: u64,
) {
    let blocks = if let Step::Submit(text) = &step {
        let bringing = present.attaching(text);
        let blocks = bringing.blocks.clone();
        for msg in before(bringing) {
            tell(live, msg);
        }
        blocks
    } else {
        Vec::new()
    };
    let step = present.sending(step, now_ms);
    if let Step::Submit(text) = step {
        super::send(
            live,
            Event::Prompt {
                agent: AgentId::MAIN,
                text,
                blocks,
            },
        );
        return;
    }
    act(step, live, scene);
}

#[cfg(test)]
mod tests;
