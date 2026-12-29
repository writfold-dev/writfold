//! Facts derived from one file alone (Phase A of the index).
use crate::layout::Kind;

/// A non-empty record identity (`!value.is_empty()`), verified at construction
/// and on Serde deserialization via Sovel's decidable refinement DSL (`A82`).
#[tauten::refined(!value.is_empty(), serde)]
pub struct RecordId(String);

/// A one-based line number (`value >= 1`), verified at construction and on
/// Serde deserialization via Sovel's decidable refinement DSL (`A82`).
#[tauten::refined(value >= 1, serde)]
pub struct LineNumber(u32);

/// A 64-character SHA-256 hex digest (`value.len() == 64`), verified at
/// construction and on Serde deserialization via Sovel's refinement DSL (`A82`).
#[tauten::refined(value.len() == 64, serde)]
pub struct Sha256Hex(String);

/// One record: its identity, where it lives, and its common fields. Every
/// other authored field is kept verbatim in `extra` (a JSON object).
#[tauten::persisted]
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Record {
    pub id: String,
    pub kind: Option<Kind>,
    /// The line that states `status` (or 1).
    pub line: u32,
    pub title: Option<String>,
    pub status: Option<String>,
    pub project: Option<String>,
    pub created: Option<String>,
    pub updated: Option<String>,
    pub summary: Option<String>,
    pub extra: String,
}

/// A `## ` section with its one-based line span.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Section {
    pub name: String,
    pub first: u32,
    pub last: u32,
}

/// One citation occurrence. `fields` is a JSON object of every field; the
/// common ones are also split out for queries.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Citation {
    pub line: u32,
    pub kind: Option<String>,
    pub repo: Option<String>,
    pub rev: Option<String>,
    pub path: Option<String>,
    pub first: Option<u32>,
    pub last: Option<u32>,
    pub blob: Option<String>,
    pub span: Option<String>,
    pub seen: Option<String>,
    pub ttl: Option<String>,
    pub state: Option<String>,
    pub marked: Option<String>,
    pub illustrative: bool,
    pub complete: bool,
    /// Why the token could not be read, if it could not.
    pub malformed: Option<String>,
    pub fields: String,
    pub raw: String,
}

/// An unresolved reference from a record (or document) to a token that
/// Phase B resolves against record IDs and aliases.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Reference {
    pub line: u32,
    pub src: String,
    pub rel: String,
    pub token: String,
    pub origin: &'static str,
    pub status: String,
    pub cite: Option<u32>,
}

/// Everything one file contributes.
#[tauten::persisted]
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub record: Option<Record>,
    pub aliases: Vec<(String, &'static str)>,
    pub sections: Vec<Section>,
    pub citations: Vec<Citation>,
    pub references: Vec<Reference>,
    /// Text for full-text search.
    pub body: String,
    /// The first `# ` heading of a Markdown file (a project README's title).
    pub heading: Option<String>,
}

/// A file the index could not read, with the reason. It is counted and
/// listed, never silently dropped.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Unreadable {
    pub path: String,
    pub reason: String,
}

#[cfg(test)]
mod tests {
    use super::{LineNumber, RecordId, Sha256Hex};

    #[test]
    fn refined_record_types_reject_invalid_values_including_serde() {
        assert_eq!(RecordId::try_new(String::new()), None);
        assert!(serde_json::from_str::<RecordId>("\"\"").is_err());
        let id: RecordId = serde_json::from_str("\"DEC-001\"").unwrap_or_else(|_| unreachable!());
        assert_eq!(id.get(), "DEC-001");

        assert_eq!(LineNumber::try_new(0), None);
        assert!(serde_json::from_str::<LineNumber>("0").is_err());
        assert_eq!(LineNumber::lit::<1>().get(), 1);

        assert_eq!(Sha256Hex::try_new("abcd".to_owned()), None);
        assert!(serde_json::from_str::<Sha256Hex>("\"abcd\"").is_err());
        let digest = "a".repeat(64);
        let parsed: Sha256Hex =
            serde_json::from_str(&format!("\"{digest}\"")).unwrap_or_else(|_| unreachable!());
        assert_eq!(parsed.get(), digest.as_str());
    }
}
