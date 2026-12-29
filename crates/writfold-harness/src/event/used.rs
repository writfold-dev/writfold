//! The counts a provider reports, and their sums for an agent (#850); and
//! the one reading of how a request ended, which the engine's sum and the
//! count of a journal both take (#1693).
use super::{Digest, Event};
use crate::id::AgentId;

/// What a provider reported one response used, in tokens. A count it did
/// not report is none: nothing is estimated (#850).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Used {
    /// Input and output together: what the context held after it.
    pub total: Option<u64>,
    pub input: Option<u64>,
    /// How much of the input was read from the provider's cache.
    pub cached: Option<u64>,
    /// How much of the input the provider wrote to its cache (#912).
    pub written: Option<u64>,
    pub output: Option<u64>,
    /// Whole seconds since this agent's previous request, as the adapter
    /// timed it: none for its first one. No time of day.
    pub after: Option<u64>,
}

impl Used {
    /// A response of which only the total is known.
    pub fn of(total: u64) -> Self {
        Used {
            total: Some(total),
            ..Used::default()
        }
    }
}

/// How a request ended, as one event of a session says it. A request that
/// was sent and has neither is in flight, or was stopped.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reply {
    /// Its counts arrived. `summary`: a cut's, beside the conversation.
    Answered {
        used: Used,
        summary: bool,
    },
    Failed,
}

impl Reply {
    /// What `event` says of one agent's request; none for any other event.
    pub fn of(event: &Event) -> Option<(AgentId, Reply)> {
        if let Event::ModelUsage { agent, used, .. } = event {
            let used = *used;
            Some((
                *agent,
                Reply::Answered {
                    used,
                    summary: false,
                },
            ))
        } else if let Event::ModelFailed { agent, .. } = event {
            Some((*agent, Reply::Failed))
        } else if let Event::Digested { agent, digest, .. } = event {
            Some((*agent, Reply::of_summary(digest)?))
        } else {
            None
        }
    }

    /// The reply to a summary's request: none where none was sent, or where
    /// it came with words and no counts, as any response may.
    pub fn of_summary(digest: &Digest) -> Option<Reply> {
        let used = digest.used?;
        if used.total.or(used.input).or(used.output).is_some() {
            Some(Reply::Answered {
                used,
                summary: true,
            })
        } else {
            digest.text.is_err().then_some(Reply::Failed)
        }
    }
}

/// What an agent has spent in this session: requests sent, and the sums of
/// what the provider reported (#850).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Spent {
    /// The requests sent.
    pub requests: u64,
    /// Those whose counts arrived.
    pub answered: u64,
    /// Those that failed or ended early.
    pub failed: u64,
    /// The requests a child was given; none for the main agent, whose
    /// budget is a prompt's.
    pub granted: Option<u64>,
    pub used: Used,
}

impl Spent {
    /// One request ended so.
    pub fn ended(&mut self, reply: Reply) {
        match reply {
            Reply::Answered { used, .. } => {
                self.answered = self.answered.saturating_add(1);
                self.add(used);
            }
            Reply::Failed => self.failed = self.failed.saturating_add(1),
        }
    }

    /// Add what `other` counts to this sum. What a child was granted is not
    /// a count of requests sent or answered: it stays.
    pub fn sum_in(&mut self, other: Spent) {
        let Spent {
            requests,
            answered,
            failed,
            granted: _,
            used,
        } = other;
        self.requests = self.requests.saturating_add(requests);
        self.answered = self.answered.saturating_add(answered);
        self.failed = self.failed.saturating_add(failed);
        self.add(used);
    }

    /// Add one response's counts. A sum is none until a response reports it.
    pub fn add(&mut self, one: Used) {
        let plus = |sum: &mut Option<u64>, count: Option<u64>| {
            if let Some(count) = count {
                *sum = Some(sum.unwrap_or(0).saturating_add(count));
            }
        };
        // `after` is one request's wait, not a count: no sum has it.
        let Used {
            total,
            input,
            cached,
            written,
            output,
            after: _,
        } = one;
        plus(&mut self.used.total, total);
        plus(&mut self.used.input, input);
        plus(&mut self.used.cached, cached);
        plus(&mut self.used.written, written);
        plus(&mut self.used.output, output);
    }
}
