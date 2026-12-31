//! A completed response, as the engine's steps.
use super::{OpenAi, sse, stream, tools, transport, wire};
use crate::providers::Wire;
use serde_json::Value;
use writfold_harness::{event::Used, id::AgentId, port::ModelStep};

/// Parsed wire response across either Responses or Chat Completions.
pub(super) struct Parsed {
    pub result: Result<stream::Reply, stream::Cut>,
    pub arrived: Option<Used>,
    pub last: Option<Value>,
}

/// The same stream and call readers serve both inspection and landing.
pub(super) fn parse(got: &transport::Got, protocol: Wire, keeps: bool) -> Parsed {
    let mut parser = sse::Sse::default();
    let frames = parser.feed(&got.body);
    let cut = got.cut.clone().or_else(|| {
        parser
            .unfinished()
            .then(|| "the stream stopped inside a frame".into())
    });
    match protocol {
        Wire::Responses => {
            let mut reader = stream::Reader::default();
            for frame in &frames {
                reader.frame(frame);
            }
            let arrived = reader.arrived();
            let last = reader.last().cloned();
            Parsed {
                result: reader.finish(cut),
                arrived,
                last,
            }
        }
        Wire::Chat => {
            let mut reader = wire::chat::stream::Reader::new(keeps);
            for frame in &frames {
                reader.frame(frame);
            }
            let arrived = reader.arrived();
            let last = reader.last().cloned();
            Parsed {
                result: reader.finish(cut),
                arrived,
                last,
            }
        }
    }
}

pub(super) fn calls(reply: &stream::Reply, model: &str) -> Result<Vec<ModelStep>, String> {
    let mut taken = Vec::new();
    for one in &reply.calls {
        if one.id.is_empty() {
            return Err("a tool call came without an ID".into());
        }
        match tools::decode(&one.name, &one.arguments) {
            Ok(mut wire) => {
                // The model that reports, and the one a `kb` statement is
                // by (#1714), are the host's to say.
                use writfold_harness::tool::Kind;
                if matches!(wire.kind, Kind::Report | Kind::Kb) {
                    wire.args = tools::signed(&wire.args, model);
                }
                taken.push(ModelStep::from(wire));
            }
            Err(why) => match tools::unread(&one.name, &one.arguments, &why) {
                Some(step) => taken.push(step),
                None => return Err(why),
            },
        }
    }
    Ok(taken)
}

impl OpenAi {
    /// A completed response as steps. A call the engine cannot take fails
    /// the whole response: nothing partial is run. The calls of one response
    /// are one step, started together and answered in the order written.
    fn steps(&mut self, agent: AgentId, reply: stream::Reply) -> Vec<ModelStep> {
        let taken = match calls(&reply, self.responding(agent).0) {
            Ok(taken) => taken,
            Err(why) => return self.failed(agent, reply.text, &why),
        };
        let said = reply
            .calls
            .into_iter()
            .map(|one| (one.id, one.name, one.arguments))
            .collect();
        self.history.said(agent, &reply.text, said);
        let mut steps = Vec::new();
        steps.extend(self.kept(agent, reply.items));
        let after = self.asked.get(&agent).and_then(|(_, after)| *after);
        steps.push(ModelStep::Usage(Used {
            after,
            ..reply.used
        }));
        if !reply.text.is_empty() {
            steps.push(ModelStep::Text(reply.text));
        }
        if taken.is_empty() {
            steps.push(ModelStep::Done);
        }
        steps.extend(taken);
        steps
    }

    /// A response, or why there is none, as steps.
    pub(super) fn finish(
        &mut self,
        agent: AgentId,
        got: Result<transport::Got, transport::Lost>,
    ) -> Vec<ModelStep> {
        let mut steps = self.read(agent, got);
        let prep_notices = self
            .sent
            .get_mut(&agent)
            .map(|s| std::mem::take(&mut s.prepared.notices))
            .unwrap_or_default();
        if let Some(taken) = super::pictures::settle_openai(self, agent, &steps) {
            if taken.resent {
                self.history.withhold.retried.insert(agent);
                let mut out: Vec<ModelStep> = prep_notices
                    .into_iter()
                    .map(|n| ModelStep::PicturesTakenOut(Box::new(n)))
                    .collect();
                out.insert(0, ModelStep::PicturesTakenOut(Box::new(taken)));
                return out;
            }
            steps.insert(0, ModelStep::PicturesTakenOut(Box::new(taken)));
        }
        for notice in prep_notices.into_iter().rev() {
            steps.insert(0, ModelStep::PicturesTakenOut(Box::new(notice)));
        }
        let steps = self.after(agent, steps);
        if matches!(steps.first(), Some(ModelStep::Again(_))) {
            return steps;
        }
        super::withhold::finish_openai(self, agent, steps)
    }

    fn read(
        &mut self,
        agent: AgentId,
        got: Result<transport::Got, transport::Lost>,
    ) -> Vec<ModelStep> {
        let got = match got {
            Ok(got) => got,
            Err(lost) => {
                if let Some(sent) = self.sent.get_mut(&agent) {
                    sent.last_fault = (Some(lost.fault), lost.status);
                }
                // A refusal for a limit is when its headers matter most.
                let mut steps = self.failed(agent, String::new(), &lost.why);
                if let Some(stated) = self.stated(agent, &lost.head, None) {
                    let used = ModelStep::Usage(Used::default());
                    steps.splice(0..0, [ModelStep::Stated(Box::new(stated)), used]);
                }
                return steps;
            }
        };
        let (protocol, keeps) = self.wire_for(agent);
        let parsed = parse(&got, protocol, keeps);
        self.hear_effort(agent, parsed.last.as_ref());
        let stated = self.stated(agent, &got.head, parsed.last.as_ref());
        self.note(agent, parsed.arrived, stated.as_ref());
        match parsed.result {
            Ok(reply) => {
                let mut steps = self.steps(agent, reply);
                if let Some(stated) = stated {
                    steps.insert(0, ModelStep::Stated(Box::new(stated)));
                }
                steps
            }
            Err(cut) => {
                if let Some(sent) = self.sent.get_mut(&agent) {
                    sent.last_fault = (Some(writfold_core::native::picture::Fault::Other), None);
                }
                self.failed(agent, cut.text, &cut.reason)
            }
        }
    }
}
