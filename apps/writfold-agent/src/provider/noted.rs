//! Each response adds one line to the record of use (#883). It is written
//! after the response has arrived and changes nothing of the step it makes:
//! no request and no event is different with the record on or off.
use super::{
    OpenAi,
    limits::{self, Head},
};
use crate::usage::Record;
use serde_json::Value;
use writfold_harness::{
    event::{Stated, Used},
    id::AgentId,
};

impl OpenAi {
    /// What a response to a request with no effort says the model took.
    pub(super) fn hear_effort(&self, agent: AgentId, last: Option<&Value>) {
        let word = last.and_then(|last| last["response"]["reasoning"]["effort"].as_str());
        if let (Some(sent), Some(word)) = (self.sent.get(&agent).filter(|sent| sent.bare), word) {
            self.reported.responded(&sent.model, word);
        }
    }

    /// Where responses are recorded. A replayed recording is not use.
    pub fn set_record(&mut self, record: Record) {
        self.record = (!self.tape.replaying()).then_some(record);
    }

    pub(super) fn note(&self, agent: AgentId, arrived: Option<Used>, stated: Option<&Stated>) {
        if let (Some(record), Some(used)) = (&self.record, arrived) {
            let (model, plan) = self.responding(agent);
            let provider = self
                .sent
                .get(&agent)
                .map_or_else(|| self.provider_of(agent), |s| s.provider.as_str());
            let via = if plan { "plan" } else { "key" };
            record.add_for(provider, via, model, used, stated);
        }
    }

    /// The limits a response stated, read by the route's row; none when it
    /// stated none (#880).
    pub(super) fn stated(
        &self,
        agent: AgentId,
        head: &Head,
        last: Option<&Value>,
    ) -> Option<Stated> {
        let windows = (limits::reader(self.responding(agent).1)?.read)(head, last);
        let at = crate::auth::now();
        (!windows.is_empty()).then_some(Stated { at, windows })
    }
}
