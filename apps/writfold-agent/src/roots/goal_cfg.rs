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

impl GoalConfig {
    /// Parse one `[goal]` key-value into an optional `(GoalConfig, line)` slot.
    pub fn set_slot(
        slot: &mut Option<(GoalConfig, usize)>,
        key: &str,
        value: &str,
        line: usize,
    ) -> Result<(), String> {
        let (cfg, _) = slot.get_or_insert((GoalConfig::default(), line));
        cfg.set(key, value)
    }

    pub fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        match key {
            "requests" => {
                let n = value
                    .parse::<u64>()
                    .ok()
                    .filter(|&n| n >= 1)
                    .ok_or("`[goal] requests` is a whole number of at least 1")?;
                self.requests = n;
            }
            "stops" => {
                let n = value
                    .parse::<u64>()
                    .ok()
                    .filter(|&n| (1..=MAX_STOPS).contains(&n))
                    .ok_or("`[goal] stops` is a whole number from 1 to 32")?;
                self.stops = n;
            }
            _ => return Err(format!("`{key}` is not a key of `[goal]`")),
        }
        Ok(())
    }
}
