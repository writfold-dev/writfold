//! `invocation.prepared:<profile>` (#250): read through
//! [`crate::runs::facts::read_prepared`] (#1394).
use super::Owed;
use crate::runs::facts::PreparedFound;
use writfold_core::account::search;
use writfold_core::guard::Fact;

/// The requirement's fact for `profile`, with the way to meet it.
pub(super) fn owed(found: Option<&PreparedFound>, profile: &str) -> Owed {
    let Some((whole, states)) = found else {
        return Owed::of(
            Fact::Unmet,
            "no current KB run to hold an invocation".into(),
        );
    };
    let witness = states.iter().any(|(a, s)| a == profile && *s == "prepared");
    let fact = search(*whole, witness);
    let text = match fact {
        Fact::Unknown => format!(
            "cannot tell whether an invocation of {profile} is prepared: the run's invocation records could not all be read"
        ),
        _ => format!(
            "no prepared invocation of {profile} in the current run; next: writfold kb agent prepare {profile} --input FILE --out DIR --for <gate>.<item>"
        ),
    };
    Owed::of(fact, text)
}
