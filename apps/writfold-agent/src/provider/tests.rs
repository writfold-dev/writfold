//! Tests of the provider: the parser and the reader on recorded streams,
//! the wire mapping and the retry law, and the adapter end to end against
//! a loopback server that plays recorded responses. No real API is called.
mod adapter;
mod adversarial;
mod answered;
mod brief;
mod chat;
mod chat_http;
mod compact;
mod cut_groups;
mod cut_in_turn;
mod first_request;
mod limits;
mod live;
pub(super) mod loopback;
mod multi_provider;
mod multi_provider_children;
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

/// #1466: Provider instructions document paste mark lines, `History::prompt`
/// frames pasted blocks with collision-free mark lines, and replaying the
/// prompt produces byte-identical wire messages (P7).
#[test]
fn pastes_are_framed_on_the_wire_and_replay_byte_identical() -> Result<(), serde_json::Error> {
    use super::{brief::INSTRUCTIONS, history::History};
    use writfold_harness::event::{PasteBlock, Released};
    use writfold_harness::id::AgentId;

    assert!(
        INSTRUCTIONS.contains("paste N"),
        "INSTRUCTIONS explains paste mark lines"
    );

    let body = "line 1\n<paste 1: 2 lines>\nline 3\n</paste 1>\nline 5\nline 6\nline 7";
    let text = format!("inspect this:\n{body}\nthanks");
    let from = "inspect this:\n".len();
    let blocks = vec![PasteBlock {
        from,
        to: from + body.len(),
        number: 1,
        edited: false,
    }];

    let mut live = History::default();
    live.release(
        AgentId::MAIN,
        &[Released::Prompt {
            text: text.clone(),
            blocks: blocks.clone(),
        }],
    );
    let live_json = serde_json::to_string(&live.wire(AgentId::MAIN))?;
    assert!(
        live_json.contains("<<paste 1: 7 lines>>") && live_json.contains("<</paste 1>>"),
        "colliding paste marks bumped depth: {live_json}"
    );

    let mut resumed = History::default();
    resumed.release(AgentId::MAIN, &[Released::Prompt { text, blocks }]);
    let resumed_json = serde_json::to_string(&resumed.wire(AgentId::MAIN))?;
    assert_eq!(resumed_json, live_json, "P7 byte-identical wire on resume");
    Ok(())
}
