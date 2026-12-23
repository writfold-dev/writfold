//! The counts a provider reports, and their sums for an agent (#850).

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

/// What an agent has spent in this session: requests sent, and the sums of
/// what the provider reported (#850).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Spent {
    pub requests: u64,
    /// The requests a child was given; none for the main agent, whose
    /// budget is a prompt's.
    pub granted: Option<u64>,
    pub used: Used,
}

impl Spent {
    /// Add one response's counts. A sum is none until a response reports it.
    pub fn add(&mut self, one: Used) {
        let plus = |sum: &mut Option<u64>, count: Option<u64>| {
            if let Some(count) = count {
                *sum = Some(sum.unwrap_or(0).saturating_add(count));
            }
        };
        plus(&mut self.used.total, one.total);
        plus(&mut self.used.input, one.input);
        plus(&mut self.used.cached, one.cached);
        plus(&mut self.used.written, one.written);
        plus(&mut self.used.output, one.output);
    }
}
