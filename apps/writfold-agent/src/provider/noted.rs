//! Each response adds one line to the record of use (#883). It is written
//! after the response has arrived and changes nothing of the step it makes:
//! no request and no event is different with the record on or off.
use super::OpenAi;
use crate::usage::Record;
use writfold_harness::{event::Used, id::AgentId};

impl OpenAi {
    /// Where responses are recorded. A replayed recording is not use.
    pub fn set_record(&mut self, record: Record) {
        self.record = (!self.tape.replaying()).then_some(record);
    }

    pub(super) fn note(&self, agent: AgentId, arrived: Option<Used>) {
        if let (Some(record), Some(used)) = (&self.record, arrived) {
            let via = if self.plan { "plan" } else { "key" };
            record.add(via, self.named(agent).0, used);
        }
    }
}
