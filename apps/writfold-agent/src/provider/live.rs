//! The words of a reply as they arrive, for the terminal to paint while
//! the response is still coming (#454). A host-side view only: the engine
//! still gets one text step when the response completes, the journal holds
//! that and nothing else, and a replay never depends on how the stream was
//! chunked. The words come from [`stream::words`], the same reading the
//! reply is made from, so what was painted equals the reply's text.
use super::{sse::Sse, stream, wire};
use crate::providers::Wire;
use std::sync::Arc;
use writfold_harness::id::AgentId;

/// Where words go: `(agent, words)`, from whichever thread reads.
pub type Sink = Arc<dyn Fn(AgentId, &str) + Send + Sync>;

/// One request's tap on its bytes.
pub struct Tap {
    sink: Option<Sink>,
    agent: AgentId,
    wire: Wire,
    sse: Sse,
    ended: bool,
}

impl Tap {
    pub fn new(sink: Option<Sink>, agent: AgentId, wire: Wire) -> Self {
        Tap {
            sink,
            agent,
            wire,
            sse: Sse::default(),
            ended: false,
        }
    }

    /// The next bytes of the stream; the words in them go to the sink as
    /// one piece, so a burst of deltas is one view.
    pub fn bytes(&mut self, bytes: &[u8]) {
        let Some(sink) = self.sink.as_ref() else {
            return;
        };
        let mut said = String::new();
        for frame in self.sse.feed(bytes) {
            if self.ended {
                break;
            }
            let (words, last) = match self.wire {
                Wire::Responses => stream::words(&frame),
                Wire::Chat => wire::chat::stream::words(&frame),
            };
            said.extend(words);
            self.ended = last;
        }
        if !said.is_empty() {
            sink(self.agent, &said);
        }
    }
}
