//! What a requirement reads of the run's own records through
//! [`crate::runs::facts`] (#1394): the subject repository, the invocations
//! (`invocation.prepared`, #250) and the delivery candidates
//! (`delivery.ready`, #475).
use super::{Facts, Place};
use crate::guard::rules::Require;
use crate::index::query::Rec;
use crate::runs::facts;
use crate::session::Session;
use crate::subject::{self, Subject};

/// The subject repository at `place`, as the gates judge it.
pub(super) fn subject_of(
    session: &Session<'_>,
    place: &Place,
    run: &Result<Rec, String>,
) -> Result<Option<Subject>, String> {
    match (&session.git, place) {
        (_, Place::Unknown(why)) => Err(why.clone()),
        (None, _) => Err("the KB is not under Git".to_owned()),
        (Some(git), Place::At(cwd)) => {
            let recorded = run
                .as_ref()
                .ok()
                .and_then(|rec| facts::recorded_subject(session, rec));
            subject::locate(session.ws, git, None, cwd, recorded.as_deref())
                .map_err(|e| format!("cannot locate the repository ({e})"))
        }
    }
}

/// The invocations and the candidates, for the rules that ask.
pub(super) fn read(
    session: &Session<'_>,
    facts: &mut Facts,
    wants: impl Fn(fn(&Require) -> bool) -> bool,
) {
    let Ok(rec) = &facts.run else { return };
    if wants(|q| matches!(q, Require::Prepared(_))) {
        facts.prepared = Some(facts::read_prepared(&session.ws.root, rec));
    }
    if wants(|q| matches!(q, Require::DeliveryReady(_))) {
        facts.delivery = Some(facts::read_deliveries(session, rec));
    }
}
