//! `[goal]` settings in the operator's `~/.config/writfold/harness.toml`
//! (#1602): default request allowance (`requests`, default 300) and early-end
//! / claim stop bound (`stops`, default 8, max 32). Operator-only.

/// Default total model requests granted to a goal.
pub const DEFAULT_REQUESTS: u64 = 300;
/// Default refused-stop / claim bound under a goal.
pub const DEFAULT_STOPS: u64 = 8;
/// Maximum allowed `[goal] stops`.
pub const MAX_STOPS: u64 = 32;

/// Parsed `[goal]` table.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GoalConfig {
    pub requests: u64,
    pub stops: u64,
}

impl Default for GoalConfig {
    fn default() -> Self {
        GoalConfig {
            requests: DEFAULT_REQUESTS,
            stops: DEFAULT_STOPS,
        }
    }
}
