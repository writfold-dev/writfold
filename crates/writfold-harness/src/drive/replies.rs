//! The model's side of the driver: each response that arrives becomes
//! events, and the summary a cut waits for is asked (#526, #1837).
use super::aside::asked_of;
use super::{Aside, Driver, Ports};
use crate::{
    engine::Engine,
    event::{Event, Named},
    port::{Landed, ModelStep, Tools},
    tool::Kind,
};

impl Driver {
    /// Land one answer, oldest first. The caller applies the entire response
    /// before returning to the edge or accepting another answer.
    /// Beside a running call an answer whose calls the host would read from
    /// the tree waits for the call to end.
    pub(super) fn land(
        &mut self,
        ports: &mut Ports<'_>,
        (beside, aside): (bool, Option<&mut Aside<'_>>),
    ) -> bool {
        let mut did = false;
        while let Some((agent, landed)) = self.flights.ready(beside) {
            did = true;
            if beside {
                let waits = |steps: &[ModelStep]| reads_the_tree(agent, steps, ports.tools);
                let defer = match &landed {
                    Landed::Steps(steps) => waits(steps),
                    Landed::Wire(wire) => ports
                        .model
                        .preview_wire(agent, wire.as_ref())
                        .as_deref()
                        .is_none_or(waits),
                };
                if defer {
                    self.flights.defer(agent, landed);
                    continue;
                }
            }
            let steps = ports.model.land(agent, landed);
            for step in &steps {
                if let ModelStep::TextWithheld(withheld) = step
                    && !withheld.calls.is_empty()
                {
                    ports.policy.withheld(agent, &withheld.calls);
                }
            }
            self.stamp(aside);
            self.replied(agent, steps, ports.tools);
            // An answer can end other turns. Apply it and withdraw their
            // tickets before accepting the next arrival.
            break;
        }
        did
    }

    /// Ask for the summary a cut waits for (#854). Its exact bytes go through
    /// the model-request site like any request's; one that is held, like one
    /// that fails, leaves the cut without a summary.
    pub(super) fn ask_digest(
        &mut self,
        engine: &mut Engine,
        ports: &mut Ports<'_>,
        aside: Option<&mut Aside<'_>>,
    ) -> bool {
        let Some((agent, cut, keep, words)) = self.digest.take() else {
            return false;
        };
        let without = |why: String| crate::event::Digest {
            text: Err(why),
            used: None,
        };
        let digest = match ports.model.digest_request(agent, keep, &words) {
            None => without("this model writes no summary".to_owned()),
            Some(bytes) => match held(agent, &bytes, ports) {
                Some(why) => without(why),
                None => {
                    let model = &mut *ports.model;
                    let work = || model.digest(agent, &bytes);
                    let kept = (engine, ports.journal.as_deref_mut(), ports.tools);
                    self.beside(work, kept, aside)
                }
            },
        };
        self.push(Event::Digested { agent, cut, digest });
        true
    }

    /// One response of the model, as events.
    pub(super) fn replied(
        &mut self,
        agent: crate::id::AgentId,
        steps: Vec<ModelStep>,
        tools: &dyn Tools,
    ) {
        // A failed response runs no call; the calls of one
        // response are one step, in the order written (#523).
        if let Some(ModelStep::Again(why)) = steps.first() {
            self.push(Event::ItemsDropped {
                agent,
                why: why.clone(),
            });
            // The same request again, built from what is left: it goes
            // through the site again, and nothing new is released.
            self.flights.ask(agent, Vec::new());
            return;
        }
        if let Some(ModelStep::PicturesTakenOut(taken)) = steps.first()
            && taken.resent
        {
            self.push(picture_dropped_event(agent, taken));
            self.flights.ask(agent, Vec::new());
            return;
        }
        if let Some(ModelStep::TextWithheld(withheld)) = steps.first()
            && withheld.resent
        {
            self.push(text_withheld_event(agent, withheld));
            self.flights.ask(agent, Vec::new());
            return;
        }
        let failed = steps
            .iter()
            .any(|step| matches!(step, ModelStep::Failed(_)));
        let mut wanted = Vec::new();
        let mut said = None;
        let mut at = None;
        for step in steps {
            apply_step(
                self,
                agent,
                step,
                failed,
                tools,
                (&mut wanted, &mut said, &mut at),
            );
        }
        if let Some(at) = at {
            self.queue.insert(
                at,
                Event::ModelCalls {
                    agent,
                    calls: wanted,
                },
            );
        }
    }
}

fn apply_step(
    driver: &mut Driver,
    agent: crate::id::AgentId,
    step: ModelStep,
    failed: bool,
    tools: &dyn Tools,
    (wanted, said, at): (
        &mut Vec<crate::event::Wanted>,
        &mut Option<Box<crate::event::Stated>>,
        &mut Option<usize>,
    ),
) {
    match step {
        ModelStep::Call {
            tool,
            kind,
            subject,
            args,
        } if !failed => {
            at.get_or_insert(driver.queue.len());
            wanted.push(asked_of(
                agent,
                Named {
                    tool,
                    kind,
                    subject,
                    args,
                },
                tools,
            ));
        }
        ModelStep::Unread {
            tool,
            kind,
            args,
            why,
        } if !failed => {
            at.get_or_insert(driver.queue.len());
            let mut call = crate::event::Wanted::plain(tool, kind, String::new(), args);
            call.unread = true;
            call.wants = Some(Err(why));
            wanted.push(call);
        }
        ModelStep::Call { .. } | ModelStep::Unread { .. } => {}
        ModelStep::Text(text) => driver.push(Event::ModelText { agent, text }),
        ModelStep::Stated(stated) => *said = Some(stated),
        ModelStep::Usage(used) => driver.push(Event::ModelUsage {
            agent,
            used,
            stated: said.take(),
        }),
        ModelStep::Failed(reason) => driver.push(Event::ModelFailed { agent, reason }),
        ModelStep::Done => driver.push(Event::ModelDone { agent }),
        ModelStep::Items { items, mark } => {
            driver.push(Event::ModelItems { agent, items, mark });
        }
        ModelStep::Dropped(why) => driver.push(Event::ItemsDropped { agent, why }),
        ModelStep::PicturesTakenOut(taken) => driver.push(picture_dropped_event(agent, &taken)),
        ModelStep::TextWithheld(withheld) => driver.push(text_withheld_event(agent, &withheld)),
        ModelStep::Again(_) => {}
    }
}

fn picture_dropped_event(agent: crate::id::AgentId, taken: &crate::tool::TakenOut) -> Event {
    Event::ItemsDropped {
        agent,
        why: format!(
            "{}\n{}",
            crate::tool::picture::TAKEN_OUT_SOURCE,
            crate::tool::picture::taken_out_payload(taken)
        ),
    }
}

fn text_withheld_event(agent: crate::id::AgentId, withheld: &crate::tool::TextWithheld) -> Event {
    Event::ItemsDropped {
        agent,
        why: format!(
            "{}\n{}",
            crate::tool::withhold::WITHHELD_SOURCE,
            crate::tool::withhold::withheld_payload(withheld)
        ),
    }
}

/// Whether the host reads the tree or the knowledge base to say what one of
/// these calls is, and records it for good: a commit's plan, a gate's need
/// of the network, folders to show. A question for the person waits too: its
/// time starts when its box opens.
fn reads_the_tree(agent: crate::id::AgentId, steps: &[ModelStep], tools: &dyn Tools) -> bool {
    steps.iter().any(|step| {
        let ModelStep::Call {
            tool,
            kind,
            subject,
            args,
        } = step
        else {
            return false;
        };
        matches!(
            kind,
            Kind::Commit | Kind::Worktree | Kind::Push | Kind::Forward | Kind::Ask
        ) || tools.needs_network(agent, tool, subject)
            || !tools.shows(agent, tool, (subject, args)).is_empty()
    })
}

/// Why the model-request site holds a request of these exact bytes; none
/// when it passes.
pub(super) fn held(
    agent: crate::id::AgentId,
    bytes: &str,
    ports: &mut Ports<'_>,
) -> Option<String> {
    let verdict = ports.policy.consult(crate::port::Asked {
        site: crate::site::Site::ModelRequest,
        agent,
        call: None,
        outcome: None,
        said: Some(bytes),
    });
    if verdict.decision == writfold_core::guard::Decision::Pass {
        return None;
    }
    let next = (verdict.fix)
        .map(|fix| format!("; next: {fix}"))
        .unwrap_or_default();
    Some(format!(
        "the model-request site held the request: {}{next}",
        verdict.reason
    ))
}
