//! The model's side of the driver: the requests of agents that are ready
//! together are put together (#526), and each response becomes events.
use super::{Aside, Driver, Ports};
use crate::{
    engine::Engine,
    event::{Event, Wanted},
    port::ModelStep,
};

impl Driver {
    /// Put every waiting request to the model together, and queue what it
    /// said, agent by agent, in the order the requests were made. False
    /// when none waits.
    pub(super) fn ask_model(
        &mut self,
        engine: &mut Engine,
        ports: &mut Ports<'_>,
        aside: Option<&mut Aside<'_>>,
    ) -> bool {
        if self.requests.is_empty() {
            return false;
        }
        let requests = self.admitted(ports);
        let model = &mut *ports.model;
        let work = |_: &_| model.next_many(&requests);
        let replies = self.beside(work, (engine, ports.journal.as_deref_mut()), aside);
        for ((agent, _), steps) in requests.iter().zip(replies) {
            self.replied(*agent, steps, ports.tools);
        }
        true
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
        let Some((agent, keep, words)) = self.digest.take() else {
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
                    let work = |_: &_| model.digest(agent, &bytes);
                    self.beside(work, (engine, ports.journal.as_deref_mut()), aside)
                }
            },
        };
        self.push(Event::Digested { agent, digest });
        true
    }

    /// The waiting requests that may go. Each is assembled, and the policy
    /// sees its exact bytes at the model-request site (#454); one it does
    /// not pass is held, never sent, and its turn fails with the reason.
    fn admitted(
        &mut self,
        ports: &mut Ports<'_>,
    ) -> Vec<(crate::id::AgentId, Vec<crate::event::Released>)> {
        let mut going = Vec::new();
        for (agent, released) in std::mem::take(&mut self.requests) {
            let Some(bytes) = ports.model.assemble(agent, &released) else {
                going.push((agent, released));
                continue;
            };
            let Some(reason) = held(agent, &bytes, ports) else {
                going.push((agent, released));
                continue;
            };
            ports.model.forget(agent);
            self.push(Event::ModelFailed { agent, reason });
        }
        going
    }

    /// One response of the model, as events.
    pub(super) fn replied(
        &mut self,
        agent: crate::id::AgentId,
        steps: Vec<ModelStep>,
        tools: &dyn crate::port::Tools,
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
            self.requests.push((agent, Vec::new()));
            return;
        }
        let failed = steps
            .iter()
            .any(|step| matches!(step, ModelStep::Failed(_)));
        let mut wanted = Vec::new();
        let mut said = None;
        let mut at = None;
        for step in steps {
            match step {
                ModelStep::Call {
                    tool,
                    kind,
                    subject,
                    args,
                } if !failed => {
                    at.get_or_insert(self.queue.len());
                    let mut want = Wanted {
                        net: tools.needs_network(agent, &tool, &subject),
                        shows: tools.shows(agent, &tool, (&subject, &args)),
                        commit: tools.plans(agent, &tool, &args).map(Box::new),
                        wants: None,
                        tool,
                        kind,
                        subject,
                        args,
                    };
                    want.wants = effects(tools, agent, &want);
                    wanted.push(want);
                }
                ModelStep::Call { .. } => {}
                ModelStep::Text(text) => self.push(Event::ModelText { agent, text }),
                ModelStep::Stated(stated) => said = Some(stated),
                ModelStep::Usage(used) => self.push(Event::ModelUsage {
                    agent,
                    used,
                    stated: said.take(),
                }),
                ModelStep::Failed(reason) => self.push(Event::ModelFailed { agent, reason }),
                ModelStep::Done => self.push(Event::ModelDone { agent }),
                ModelStep::Items { items, mark } => {
                    self.push(Event::ModelItems { agent, items, mark });
                }
                ModelStep::Dropped(why) => self.push(Event::ItemsDropped { agent, why }),
                ModelStep::Again(_) => {}
            }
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

/// What the call's tool says of its effects; the one time it is asked.
fn effects(
    tools: &dyn crate::port::Tools,
    agent: crate::id::AgentId,
    want: &Wanted,
) -> Option<crate::event::Said> {
    let tool = tools.find(&want.tool)?;
    let wants = tool.effects(agent, &want.asked(agent), tools.places());
    Some(wants.map(Box::new))
}

/// Why the model-request site holds a request of these exact bytes; none
/// when it passes.
fn held(agent: crate::id::AgentId, bytes: &str, ports: &mut Ports<'_>) -> Option<String> {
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
