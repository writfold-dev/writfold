//! `called_by = "person"` (RFC 2026-12-19-wired-and-used): on a tool, a
//! skill, an agent profile, a gate and a delivery mode, it says a person
//! starts this and nothing else needs to name it. Its one value is
//! `"person"`. It is in no digest and changes no judgement; it only keeps
//! `def.unreferenced` quiet.
use super::{Check, Field};

/// The key.
pub const KEY: &str = "called_by";
/// Its one value.
pub const PERSON: &str = "person";

/// Check the key: absent, or `"person"`.
pub fn check(c: &mut Check<'_>) {
    if let Field::Got(v) = c.text(KEY)
        && v.str() != PERSON
    {
        let why = format!("`{KEY}` is {:?}, not {PERSON:?}", v.str());
        c.unknown_value(v.span, why, "not known", v.str(), &[PERSON], '"');
    }
}

/// Whether a definition file's text says `called_by = "person"`.
pub fn is_person(text: &str) -> bool {
    super::graph_edges::words(text, KEY)
        .iter()
        .any(|(w, _)| w == PERSON)
}
