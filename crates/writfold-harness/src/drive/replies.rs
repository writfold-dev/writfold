//! The model's side of the driver: the requests of agents that are ready
//! together are put together (#526), and each response becomes events.
use super::{Driver, Ports};
use crate::{
    event::{Event, View, Wanted},
    port::ModelStep,
};

impl Driver {
    /// Put every waiting request to the model together, and queue what it
    /// said, agent by agent, in the order the requests were made. `None`
    /// when none waits.
    pub(super) fn ask_model(&mut self, ports: &mut Ports<'_>) -> Option<Vec<View>> {
        if self.requests.is_empty() {
            return None;
        }
        let requests = self.admitted(ports);
        let replies = ports.model.next_many(&requests);
        for ((agent, _), steps) in requests.iter().zip(replies) {
            self.replied(*agent, steps, ports.tools);
        }
        Some(Vec::new())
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
            let verdict = ports.policy.consult(crate::port::Asked {
                site: crate::site::Site::ModelRequest,
                agent,
                call: None,
                outcome: None,
                said: Some(&bytes),
            });
            if verdict.decision == writfold_core::guard::Decision::Pass {
                going.push((agent, released));
                continue;
            }
            ports.model.forget(agent);
            let next = verdict
                .fix
                .map(|fix| format!("; next: {fix}"))
                .unwrap_or_default();
            let reason = format!(
                "the model-request site held the request: {}{next}",
                verdict.reason
            );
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
        let failed = steps
            .iter()
            .any(|step| matches!(step, ModelStep::Failed(_)));
        let mut wanted = Vec::new();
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
                    wanted.push(Wanted {
                        net: tools.needs_network(agent, &tool, &subject),
                        tool,
                        kind,
                        subject,
                        args,
                    });
                }
                ModelStep::Call { .. } => {}
                ModelStep::Text(text) => self.push(Event::ModelText { agent, text }),
                ModelStep::Usage(tokens) => self.push(Event::ModelUsage { agent, tokens }),
                ModelStep::Failed(reason) => self.push(Event::ModelFailed { agent, reason }),
                ModelStep::Done => self.push(Event::ModelDone { agent }),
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
