//! Pure syntax codecs for authored documents, citations and tool payloads.

mod citation_fields;
pub mod citations;
mod code_cite;
pub mod defs;
pub mod diag;
mod document_edit;
mod document_lines;
pub mod documents;
pub mod frontmatter;
pub mod instant;
mod line_range;
pub mod material;
pub mod read_contract;
mod slice;
pub mod snapshot;
mod unicode;
mod unicode_data;
pub mod url;

/// Syntax refusal, separate from source acquisition or authority admission.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct CodecError {
    message: String,
}

impl CodecError {
    pub(crate) fn malformed(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}
