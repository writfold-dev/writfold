//! A completed response, as the engine's steps.
use super::{OpenAi, stream, tools};
use writfold_harness::{event::Used, id::AgentId, port::ModelStep};

impl OpenAi {
    /// A completed response as steps. A call the engine cannot take fails
    /// the whole response: nothing partial is run. The calls of one response
    /// are one step, started together and answered in the order written.
    pub(super) fn steps(&mut self, agent: AgentId, reply: stream::Reply) -> Vec<ModelStep> {
        let mut taken = Vec::new();
        for one in &reply.calls {
            if one.id.is_empty() {
                return self.failed(agent, reply.text, "a tool call came without an ID");
            }
            match tools::decode(&one.name, &one.arguments) {
                Ok(mut wire) => {
                    // The model that reports, and the one a `kb` statement is
                    // by (#1714), are the host's to say.
                    use writfold_harness::tool::Kind;
                    if matches!(wire.kind, Kind::Report | Kind::Kb) {
                        wire.args = tools::signed(&wire.args, self.named(agent).0);
                    }
                    taken.push((one, ModelStep::from(wire)));
                }
                Err(why) => match tools::unread(&one.name, &one.arguments, &why) {
                    Some(step) => taken.push((one, step)),
                    None => return self.failed(agent, reply.text, &why),
                },
            }
        }
        let said = (taken.iter())
            .map(|(one, _)| (one.id.clone(), one.name.clone(), one.arguments.clone()))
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
        steps.extend(taken.into_iter().map(|(_, step)| step));
        steps
    }
}
