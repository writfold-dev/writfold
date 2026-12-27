//! `saw` (#1845, #1818): what the writer of a receipt or statement had
//! seen. A record carries the names of the records of its gate about the
//! same bytes that no other such record named, in its writer's tree when it
//! was written: the heads its writer had. Nothing judges by the key yet; it
//! is written so that the records of open runs carry it when the rule reads
//! it.
use super::receipt;
use super::statement::{self, Statement};
use std::collections::BTreeSet;

/// The names of `records` that none of them names, in order.
fn heads<'a>(records: &[(&'a str, &'a [String])]) -> Vec<String> {
    let named: BTreeSet<&str> = (records.iter())
        .flat_map(|(_, saw)| saw.iter().map(String::as_str))
        .collect();
    let heads: BTreeSet<&str> = (records.iter().map(|(name, _)| *name))
        .filter(|name| !named.contains(name))
        .collect();
    heads.into_iter().map(str::to_owned).collect()
}

/// The heads among the receipts that read and are about the same bytes as
/// `like` says: its gate, repository, definition, content and record.
pub(super) fn receipts(filed: &[super::status::Filed], like: &About<'_>) -> Vec<String> {
    let same: Vec<(&str, &[String])> = (filed.iter())
        .filter_map(|f| Some((f.name.as_str(), f.parsed.as_ref().ok()?)))
        .filter(|(_, r)| {
            r.gate == like.gate
                && r.repo == like.subject
                && r.definition == like.definition
                && r.scope == like.content
                && r.form == like.form
                && r.record.as_ref() == like.record
        })
        .map(|(name, r): (&str, &receipt::Receipt)| (name, r.saw.as_slice()))
        .collect();
    heads(&same)
}

/// `said` with what its writer had seen among the statements about the same
/// bytes, attested and waived alike.
pub fn stamped(filed: &[statement::Filed], mut said: Statement) -> Statement {
    let same: Vec<(&str, &[String])> = (filed.iter())
        .filter_map(|f| Some((f.name.as_str(), f.parsed.as_ref().ok()?)))
        .filter(|(_, s)| {
            s.obligation == said.obligation
                && s.subject == said.subject
                && s.definition == said.definition
                && s.content == said.content
                && s.form.unwrap_or(1) == said.form.unwrap_or(1)
        })
        .map(|(name, s)| (name, s.saw.as_slice()))
        .collect();
    said.saw = heads(&same);
    said
}

/// The bytes a receipt is about.
pub struct About<'a> {
    pub gate: &'a str,
    pub subject: &'a str,
    pub definition: &'a str,
    pub content: &'a str,
    pub form: u64,
    /// The KB record it is about (`gate run --record`).
    pub record: Option<&'a super::record::About>,
}

/// The `saw` of a record as read: absent or of another shape, nothing.
pub(super) fn read(value: &serde_json::Value) -> Vec<String> {
    (value.get("saw").and_then(serde_json::Value::as_array))
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_heads_are_what_no_record_names() {
        let (none, first, both) = (
            Vec::new(),
            vec!["a".to_owned()],
            vec!["b".to_owned(), "c".to_owned()],
        );
        let series: [(&str, &[String]); 2] = [("a", &none), ("b", &first)];
        assert_eq!(heads(&series), ["b"]);
        // Two writers that did not see each other leave two heads, and one
        // that saw both leaves one.
        let forked: [(&str, &[String]); 3] = [("a", &none), ("c", &first), ("b", &first)];
        assert_eq!(heads(&forked), ["b", "c"]);
        let joined: [(&str, &[String]); 4] =
            [("a", &none), ("b", &first), ("c", &first), ("d", &both)];
        assert_eq!(heads(&joined), ["d"]);
    }
}
