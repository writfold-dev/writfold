//! How a session's thread makes its model.
use super::Make;
use crate::providers::reported::Reported;
use std::sync::{Arc, mpsc::Sender};
use writfold_harness::event::{ModelChoice, View};

/// How a session's thread makes its model.
pub(super) fn maker(
    choice: ModelChoice,
    (tape, source, reported): (crate::provider::Tape, crate::auth::Source, Reported),
    record: crate::usage::Record,
) -> Make {
    Box::new(move |sink| {
        let mut model = crate::provider::OpenAi::from_source(choice, tape, source, false)?;
        model.set_live(sink);
        model.set_record(record);
        model.set_reported(reported);
        let cancel = model.canceller();
        Ok((
            Box::new(model) as Box<dyn writfold_harness::port::Model>,
            cancel,
        ))
    })
}

/// The words of a reply, painted as they arrive: views from the wire, never
/// events, never journaled.
pub(super) fn sink(seen: &Sender<Vec<View>>) -> crate::provider::Sink {
    let words = seen.clone();
    Arc::new(move |agent, text| {
        let text = text.to_owned();
        drop(words.send(vec![View::Delta { agent, text }]));
    })
}
