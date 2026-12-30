//! Tolerant decoders: one file in, facts out, no IO. A file that cannot
//! yield what its kind needs is unreadable, with a reason; unknown fields and
//! unknown vocabulary are kept, never rejected.
#[cfg(any(test, kani))]
mod bounded;
pub mod cite;
mod document;
pub mod json;
mod lines;
pub mod mention;
pub mod vref;

pub use lines::{field_line, sections, ticket, unmerged, unmerged_reason};

use crate::layout::Kind;
use crate::model::{Facts, Reference};

/// Facts for `path` (root-relative) of `kind`, or why it is unreadable.
pub fn parse(path: &str, kind: Kind, bytes: &[u8]) -> Result<Facts, String> {
    read(path, kind, bytes, true)
}

/// [`parse`] without the scan of the text for mentions: every fact of
/// the file but the references its prose makes by naming something. That
/// scan is what a file of many such words costs, and a hook's view of
/// the index reads no reference (`index::lens`, #1285).
pub fn structure(path: &str, kind: Kind, bytes: &[u8]) -> Result<Facts, String> {
    read(path, kind, bytes, false)
}

fn is_structured_json(kind: Kind) -> bool {
    match kind {
        Kind::Asset | Kind::Relationship | Kind::Run => true,
        Kind::Dossier
        | Kind::Proposal
        | Kind::Ticket
        | Kind::Investigation
        | Kind::Signature
        | Kind::Runbook
        | Kind::Checkpoint
        | Kind::Correction
        | Kind::Project
        | Kind::ProjectLog
        | Kind::Evidence
        | Kind::Provenance
        | Kind::Doc => false,
    }
}

#[expect(
    clippy::map_err_ignore,
    reason = "Utf8Error only carries a byte offset; the refusal names the field that was not UTF-8"
)]
fn read(path: &str, kind: Kind, bytes: &[u8], mentions: bool) -> Result<Facts, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "not UTF-8 text".to_owned())?;
    if path.ends_with(".md")
        && let Some(line) = unmerged(text)
    {
        return Err(unmerged_reason(line));
    }
    let structured = is_structured_json(kind);
    let mut facts = if kind == Kind::Provenance {
        crate::provenance::parse(text)?;
        Facts::default()
    } else if structured {
        json::parse(path, kind, text)?
    } else if path.ends_with(".json") {
        json::document(path, text)?
    } else {
        document::parse(path, kind, text)?
    };
    let markdown = path.ends_with(".md");
    if markdown {
        facts.sections = sections(text);
        facts.citations.extend(cite::tokens(text));
        facts.heading = first_heading(text);
    }
    let src = facts
        .record
        .as_ref()
        .map_or_else(|| format!("doc:{path}"), |r| r.id.clone());
    for (ord, citation) in facts.citations.iter().enumerate() {
        if let Some(token) = cite::target(citation) {
            facts.references.push(Reference {
                line: citation.line,
                src: src.clone(),
                rel: "cites".into(),
                token,
                origin: "cite",
                status: "explicit".into(),
                cite: u32::try_from(ord).ok(),
            });
        }
    }
    // Record JSON is structured: its fields are already field edges.
    let from = if structured {
        None
    } else if markdown {
        Some(mention::body_start(text))
    } else {
        Some(1)
    };
    for (token, line) in from
        .filter(|_| mentions)
        .map(|from| mention::scan(text, from))
        .unwrap_or_default()
    {
        facts.references.push(Reference {
            line,
            src: src.clone(),
            rel: "mentions".into(),
            token,
            origin: "mention",
            status: "inferred".into(),
            cite: None,
        });
    }
    facts.body = text.to_owned();
    Ok(facts)
}

/// The first `# ` heading outside the front matter, if any.
pub fn first_heading(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix("# "))
        .map(|title| title.trim().to_owned())
        .filter(|title| !title.is_empty())
}

/// A list value written `[a, b]`; a bare non-empty value is one item.
pub fn list(value: &str) -> Vec<String> {
    let value = value.trim();
    if value.starts_with('[') {
        writfold_sources::frontmatter::split_list_value(value)
            .into_iter()
            .map(|item| unquote(item).to_owned())
            .filter(|item| !item.is_empty())
            .collect()
    } else if value.is_empty() || matches!(value, "null" | "none" | "~") {
        Vec::new()
    } else {
        vec![unquote(value).to_owned()]
    }
}

fn unquote(value: &str) -> &str {
    let value = value.trim();
    value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(value)
}

/// A field reference with its provenance.
pub fn reference(src: &str, rel: &str, token: String, line: u32) -> Reference {
    Reference {
        line,
        src: src.to_owned(),
        rel: rel.to_owned(),
        token,
        origin: "field",
        status: "explicit".into(),
        cite: None,
    }
}

/// The token a typed list item resolves through: `prefix` is added unless
/// the item already carries it.
pub fn typed(prefix: &str, item: &str) -> String {
    if item.starts_with(prefix) {
        item.to_owned()
    } else {
        format!("{prefix}{item}")
    }
}

#[cfg(test)]
mod tests {
    use super::{field_line, list, parse, sections, structure, ticket};
    use crate::layout::classify;

    /// The structure of a file is all its facts but the mentions.
    #[test]
    fn the_structure_of_a_file_is_its_facts_without_the_mentions() -> Result<(), String> {
        let path = "ktlo/2026/gen-1-x.md";
        let text = "---\nticket: GEN-1\ntitle: One\nassets: [harbor-api]\nstatus: todo\n---\n\n# GEN-1\n\n## Notes\n\nSee harbor-api, c0ffee12 and \u{27e6}cite kind=web url=https://example.invalid/a seen=2026-01-01T00:00Z ttl=30d\u{27e7}.\n";
        let kind = classify(path).ok_or("an input")?;
        let whole = parse(path, kind, text.as_bytes())?;
        let bare = structure(path, kind, text.as_bytes())?;
        let mentioned = |facts: &crate::model::Facts| {
            let mentions = facts.references.iter().filter(|r| r.origin == "mention");
            mentions.count()
        };
        assert!(mentioned(&whole) > 0, "the test's file mentions nothing");
        assert_eq!(mentioned(&bare), 0);
        assert!(!bare.references.is_empty(), "its fields and citations stay");
        let mut rest = whole.clone();
        rest.references.retain(|r| r.origin != "mention");
        assert_eq!(format!("{rest:?}"), format!("{bare:?}"));
        assert!(bare.record.is_some() && !bare.sections.is_empty());
        assert!(!bare.citations.is_empty());
        Ok(())
    }

    #[test]
    fn helpers() {
        let text = "---\nid: x\nstatus: open\n---\n# T\n## A\nx\n```\n## not\n```\n## B\ny\n";
        let found = sections(text);
        let names: Vec<_> = found
            .iter()
            .map(|s| (s.name.as_str(), s.first, s.last))
            .collect();
        assert_eq!(names, [("A", 6, 10), ("B", 11, 12)]);
        assert_eq!(field_line(text, "status"), 3);
        assert_eq!(list("[a, \"b, c\", ]"), ["a", "b, c"]);
        assert_eq!(list("solo"), ["solo"]);
        assert_eq!(ticket("abc 12").as_deref(), Some("ABC-12"));
        assert_eq!(ticket("{ABC-12}").as_deref(), Some("ABC-12"));
        assert_eq!(ticket("ABC-12x"), None);
    }
}
