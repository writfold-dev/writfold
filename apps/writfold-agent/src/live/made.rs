//! How a session's thread makes its model.
use super::{Cancels, Make, Model, OpenedSession, Where};
use crate::{providers::reported::Reported, wake::Post};
use std::sync::Arc;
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

type StartedSession = (Box<dyn Model>, Arc<Cancels>, OpenedSession);

/// Make the model and open the session it will answer for on the worker.
pub(super) fn start(
    at: &Where,
    make: Make,
    limit: u64,
    seen: &Post<Vec<View>>,
) -> Result<StartedSession, String> {
    let (mut model, cancel) =
        make(sink(seen)).map_err(|why| format!("cannot start the model: {why}"))?;
    let hard = model
        .choice()
        .map_or(0, |choice| crate::provider::hard_at(limit, &choice.id));
    let opened = super::open(at, &mut *model, (limit, hard)).map_err(|why| why.to_string())?;
    Ok((model, cancel, opened))
}

/// The words of a reply, painted as they arrive: views from the wire, never
/// events, never journaled.
fn sink(seen: &Post<Vec<View>>) -> crate::provider::Sink {
    let words = seen.clone();
    Arc::new(move |agent, text| {
        let text = text.to_owned();
        drop(words.send(vec![View::Delta { agent, text }]));
    })
}
