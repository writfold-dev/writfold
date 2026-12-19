//! What a requirement reads of the run's own records: the subject
//! repository, the invocations (`invocation.prepared`, #250) and the
//! delivery candidates (`delivery.ready`, #475).
use super::{Facts, Place, delivery, prepared};
use crate::gate::subject::{self, Subject};
use crate::guard::rules::Require;
use crate::index::query::Rec;
use crate::session::Session;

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
                .and_then(|rec| crate::gate::recorded(session, rec));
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
        facts.prepared = Some(prepared::gather(&session.ws.root, rec));
    }
    if wants(|q| matches!(q, Require::DeliveryReady(_))) {
        facts.delivery = Some(delivery::gather(session, rec));
    }
}
