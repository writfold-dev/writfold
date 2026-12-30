//! Mail to a driven sitting while it works (#1082;
//! `docs/rfcs/2026-12-23-sitting-mail.md`, `"writfold-inbox/1"`).
//!
//! One append-only file beside the journal (`session-<id>.inbox.jsonl`) is the
//! way in; the journal (with `fate` host lines) is the way out. Admission of
//! every inbox line goes through Core's proved `native::absent::takes`.
pub mod cli;
pub mod format;
pub mod sitting;
pub mod wait;
mod watch;

#[cfg(test)]
mod tests;

pub use cli::{DrivenBounds, extract_bounds, main_with};
pub use format::path;
pub use sitting::SittingInbox;
