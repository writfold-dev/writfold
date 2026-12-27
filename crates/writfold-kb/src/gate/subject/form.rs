//! The form of the scope digest, and what is said of a filing (a receipt,
//! a statement, a checklist row) that holds a digest of another form. The
//! digests of two forms are never equal, so such a filing is stale; this
//! is only the reason given for it.
use serde_json::Value;

/// The form of the scope digest. Form 1 held a path's blob alone, and so
/// did not see the executable bit, a file in a link's place, or which
/// commit of a submodule was checked out. A filing says which form its
/// digest has (`subject.form`), and one that says none is of form 1.
pub const FORM: u64 = 2;

/// The form of the scope digest a filing holds.
pub fn form_of(filing: &Value) -> u64 {
    let form = filing.pointer("/subject/form");
    form.and_then(Value::as_u64).unwrap_or(1)
}

/// Why the digest `whose` filing holds, of form `form`, cannot be compared
/// with the present one, and what to do: `again` for an older form. `None`
/// for this form.
pub fn form_why(form: u64, whose: &str, again: &str) -> Option<String> {
    match form.cmp(&FORM) {
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Less => Some(format!(
            "{whose} scope digest is of an older form, which did not cover links, the executable bit or a submodule's commit; {again}"
        )),
        std::cmp::Ordering::Greater => Some(format!(
            "{whose} scope digest is of a newer form than this Writfold makes; update Writfold here"
        )),
    }
}

/// The word for a ground that rests on a digest of another form.
pub fn form_word(form: u64) -> Option<&'static str> {
    match form.cmp(&FORM) {
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Less => Some("older-form"),
        std::cmp::Ordering::Greater => Some("newer-form"),
    }
}
