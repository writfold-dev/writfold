//! A refused call may have a way out the operator can take (#456): the
//! policy says so, and the engine raises it as a request no call waits on.
use super::{Driver, Ports};
use crate::{event::Event, id::AgentId, tool::Call};
use writfold_core::guard::Decision;

impl Driver {
    /// After a verdict that refused `call`: ask the policy for a way out.
    pub(super) fn way_out(&mut self, agent: AgentId, call: &Call, ports: &mut Ports<'_>) {
        if let Some(question) = ports.policy.way_out(agent, call) {
            self.push(Event::WayOut { question });
        }
    }

    /// After `call` returned: ask the host whether what it met is something
    /// the operator may widen (#956).
    pub(super) fn offered(&mut self, agent: AgentId, call: &Call, ports: &mut Ports<'_>) {
        if let Some(question) = ports.policy.after(agent, call) {
            self.push(Event::WayOut { question });
        }
    }
}

/// Whether a verdict refuses.
pub(super) fn refuses(decision: Decision) -> bool {
    decision != Decision::Pass
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        drive::Ports,
        engine::Engine,
        event::View,
        id::RequestId,
        mock::{ScriptedModel, demo},
        port::{Asked, ModelStep, Policy},
        question::{Choice, Question},
        site::{Site, Verdict},
        tool::Kind,
    };

    /// A policy that refuses every change and offers the operator a way out.
    #[derive(Default)]
    struct Holding {
        settled: Vec<String>,
    }

    impl Policy for Holding {
        fn consult(&mut self, asked: Asked<'_>) -> Verdict {
            match (asked.site, asked.call) {
                (Site::PreTool, Some(call)) if call.kind == Kind::Write => {
                    Verdict::deny("attempts do not reconcile: a-1", "answer the request")
                }
                _ => Verdict::pass(),
            }
        }

        fn way_out(&mut self, _agent: AgentId, _call: &Call) -> Option<Question> {
            Some(Question {
                text: "attempts do not reconcile: a-1".into(),
                options: vec![
                    ("abandon the attempt".into(), "record it as failed".into()),
                    ("leave it open".into(), "changes stay refused".into()),
                ],
                many: false,
                typed: false,
                grant: false,
                claim: false,
            })
        }

        fn settle(&mut self, _about: &str, label: &str) -> String {
            self.settled.push(label.to_owned());
            format!("did: {label}")
        }
    }

    #[test]
    fn a_refused_call_raises_the_way_out_and_the_answer_is_carried_out_once() {
        let (mut engine, _) = Engine::new();
        let mut model = ScriptedModel::default();
        model.script(
            AgentId::MAIN,
            vec![vec![ModelStep::Call {
                tool: "edit".to_owned(),
                kind: Kind::Write,
                subject: "src/config.rs".to_owned(),
                args: String::new(),
            }]],
        );
        let (mut policy, tools) = (Holding::default(), demo::tools());
        let mut driver = Driver::default();
        driver.push(Event::Prompt {
            agent: AgentId::MAIN,
            text: "go".to_owned(),
            blocks: Vec::new(),
        });
        let mut ports = Ports {
            model: &mut model,
            policy: &mut policy,
            tools: &tools,
            journal: None,
        };
        let shown = driver.settle(&mut engine, &mut ports, 1_000);
        assert!(shown.iter().any(|view| matches!(
            view,
            View::Asked {
                question: Some(_),
                ..
            }
        )));
        driver.push(Event::OperatorChose {
            request: RequestId(1),
            choice: Choice::Picks(vec![1]),
        });
        let shown = driver.settle(&mut engine, &mut ports, 1_001);
        assert!(shown.iter().any(|view| matches!(
            view,
            View::Notice { text, .. } if text == "did: abandon the attempt"
        )));
        assert_eq!(policy.settled, ["abandon the attempt"]);
    }
}
