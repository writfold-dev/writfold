//! Writfold KB index and workspace store (#1393): the workspace, the pin,
//! the derived SQLite index, and the atomic write protocol.
//!
//! Knows `writfold-records`, `writfold-runtime`, `writfold-sources`,
//! `writfold-core`, `writfold-domain`, and SQLite; nothing of gates, plans,
//! guards, or vocabulary.
#![forbid(unsafe_code)]

pub mod atomic;
mod deadline;
pub mod draft;
pub mod error;
pub mod files;
pub mod index;
pub mod pin;
pub mod place;
pub mod published;
pub mod shell;
pub mod time;
pub mod tmpdir;
pub mod workspace;

pub use workspace::seat;
pub use writfold_records::{cursor, hex, layout, model, parse, provenance};
