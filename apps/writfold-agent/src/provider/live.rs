//! The words of a reply as they arrive, for the terminal to paint while
//! the response is still coming (#454). A host-side view only: the engine
//! still gets one text step when the response completes, the journal holds
//! that and nothing else, and a replay never depends on how the stream was
//! chunked. The words come from [`wire::words`], the same reading the
//! reply is made from, so what was painted equals the reply's text.
use super::{sse::Sse, transport::Tapped, wire};
use crate::providers::wire::Wire;
use std::sync::Arc;
use writfold_harness::id::AgentId;

/// What there is to paint of a request under way.
#[derive(Clone, Copy, Debug)]
pub enum Heard<'a> {
    /// Words of the reply.
    Words(&'a str),
    /// It waits this many seconds to be sent again; 0 when the wait is over.
    Resting(u64),
}

/// Where it goes, from whichever thread reads.
pub type Sink = Arc<dyn Fn(AgentId, Heard<'_>) + Send + Sync>;

/// One request's tap on its bytes.
pub struct Tap {
    sink: Option<Sink>,
    agent: AgentId,
    sse: Sse,
    form: Wire,
    ended: bool,
}

impl Tap {
    pub fn new(sink: Option<Sink>, agent: AgentId, form: Wire) -> Self {
        Tap {
            sink,
            agent,
            sse: Sse::default(),
            form,
            ended: false,
        }
    }

    /// What the transport says of the request.
    pub fn heard(&mut self, tapped: Tapped<'_>) {
        match tapped {
            Tapped::Bytes(bytes) => self.bytes(bytes),
            Tapped::Wait(wait) => {
                if let Some(sink) = self.sink.as_ref() {
                    sink(self.agent, Heard::Resting(wait.as_secs()));
                }
            }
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
            let (words, last) = wire::words(self.form, &frame);
            said.extend(words);
            self.ended = last;
        }
        if !said.is_empty() {
            sink(self.agent, Heard::Words(&said));
        }
    }
}
