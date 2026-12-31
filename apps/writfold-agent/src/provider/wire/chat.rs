//! OpenAI-compatible Chat Completions streaming wire (#1121):
//! deterministic request builder (`request`), incremental SSE chunk parser
//! (`stream`), and live delta extractor, all behind the same `Model` port as
//! the Responses wire.

pub mod request;
pub mod stream;
