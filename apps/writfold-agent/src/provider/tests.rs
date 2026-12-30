//! Tests of the provider: the parser and the reader on recorded streams,
//! the wire mapping and the retry law, and the adapter end to end against
//! a loopback server that plays recorded responses. No real API is called.
mod adapter;
mod adversarial;
mod answered;
mod brief;
mod compact;
mod cut_groups;
mod cut_in_turn;
mod first_request;
mod limits;
mod live;
pub(super) mod loopback;
mod parallel;
mod pictures;
mod pictures_flow;
mod plan;
mod prefix;
mod replayed;
mod resume;
mod schema;
mod stopped;
mod tape;
mod unread;
mod wire;
mod withhold;

pub(crate) const TEXT: &str = include_str!("fixtures/text.sse");
pub(crate) const CALL: &str = include_str!("fixtures/call.sse");
pub(crate) const FAILED: &str = include_str!("fixtures/failed.sse");
pub(crate) const TRUNCATED: &str = include_str!("fixtures/truncated.sse");
pub(crate) const INCOMPLETE: &str = include_str!("fixtures/incomplete.sse");
pub(crate) const UNFINISHED_CALL: &str = include_str!("fixtures/unfinished_call.sse");
pub(crate) const KEY: &str = "sk-test-SECRETKEY1234567890";
