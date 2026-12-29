//! `[tasks]` settings in `harness.toml` (#989): `on` is operator-only
//! (default `false` in dev.92); `session`, `agent`, `hours`, `wake`, and
//! `wakes` can only be lowered / turned off by a project file via Core's
//! proved `native::task::{lower, waking}`.
use writfold_core::native::task::{Sitting, lower, waking};
use writfold_harness::event::TaskConfig;

pub const DEFAULT_SESSION: usize = 4;
pub const DEFAULT_AGENT: usize = 2;
pub const DEFAULT_HOURS: u64 = 8;
pub const DEFAULT_WAKES: u32 = 3;
pub const MAX_WAKES: u32 = 12;

/// Parsed `[tasks]` table (optional fields so project files can override a
/// subset and only narrow).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TasksDeclared {
    /// Operator-only switch; default `false`.
    pub on: Option<(bool, usize)>,
    pub session: Option<usize>,
    pub agent: Option<usize>,
    pub hours: Option<u64>,
    pub wake: Option<bool>,
    pub wakes: Option<u32>,
}

impl TasksDeclared {
    /// Parse one `[tasks]` key-value into an optional slot.
    pub fn set_slot(
        slot: &mut Option<TasksDeclared>,
        key: &str,
        value: &str,
        line: usize,
    ) -> Result<(), String> {
        slot.get_or_insert_with(TasksDeclared::default)
            .set(key, value, line)
    }

    pub fn set(&mut self, key: &str, value: &str, line: usize) -> Result<(), String> {
        match key {
            "on" => {
                let b = value
                    .parse::<bool>()
                    .map_err(|why| format!("`on` is true or false: {why}"))?;
                self.on = Some((b, line));
            }
            "wake" => {
                let b = value
                    .parse::<bool>()
                    .map_err(|why| format!("`wake` is true or false: {why}"))?;
                self.wake = Some(b);
            }
            "session" => {
                let n = value
                    .parse::<usize>()
                    .ok()
                    .filter(|&n| n >= 1)
                    .ok_or("`session` is a whole number of at least 1")?;
                self.session = Some(n);
            }
            "agent" => {
                let n = value
                    .parse::<usize>()
                    .ok()
                    .filter(|&n| n >= 1)
                    .ok_or("`agent` is a whole number of at least 1")?;
                self.agent = Some(n);
            }
            "hours" => {
                let n = value
                    .parse::<u64>()
                    .ok()
                    .filter(|&n| n >= 1)
                    .ok_or("`hours` is a whole number of at least 1")?;
                self.hours = Some(n);
            }
            "wakes" => {
                let n = value
                    .parse::<u32>()
                    .ok()
                    .filter(|&n| n <= MAX_WAKES)
                    .ok_or("`wakes` is a whole number from 0 to 12")?;
                self.wakes = Some(n);
            }
            _ => return Err(format!("`{key}` is not a key of `[tasks]`")),
        }
        Ok(())
    }
}

/// Parse `[goal]`, `[tasks]`, `[effects]`, or `[ask]` keys for `roots::parse`.
pub fn set_extra(
    declared: &mut super::Declared,
    table: &str,
    key: &str,
    value: &str,
    line: usize,
) -> Result<bool, String> {
    match (table, key) {
        ("goal", k) => super::GoalConfig::set_slot(&mut declared.goal, k, value, line)?,
        ("tasks", k) => TasksDeclared::set_slot(&mut declared.tasks, k, value, line)?,
        ("effects", name) => {
            let word = value
                .strip_prefix('"')
                .and_then(|r| r.strip_suffix('"'))
                .filter(|w| ["held", "ask", "off"].contains(w))
                .ok_or("a standing is \"held\", \"ask\" or \"off\"")?;
            declared
                .effects
                .push((name.to_owned(), word.to_owned(), line));
        }
        ("ask", "wait_s") => {
            let seconds = value
                .parse::<u64>()
                .map_err(|why| format!("`wait_s` is a whole number of seconds: {why}"))?;
            declared.ask_wait = Some((seconds, line));
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Combine operator and project `[tasks]` declarations using Core's proved
/// `native::task::lower` and `native::task::waking` (#989).
pub fn resolve(
    operator: Option<TasksDeclared>,
    projects: &[TasksDeclared],
    sitting: Sitting,
) -> TaskConfig {
    let op = operator.unwrap_or_default();
    let mut cfg = TaskConfig {
        on: op.on.is_some_and(|(on, _)| on),
        session: op.session.unwrap_or(DEFAULT_SESSION),
        agent: op.agent.unwrap_or(DEFAULT_AGENT),
        hours: op.hours.unwrap_or(DEFAULT_HOURS),
        wake: op.wake.unwrap_or(true),
        wakes: op.wakes.unwrap_or(DEFAULT_WAKES),
        sitting,
    };
    for proj in projects {
        cfg.session = lower(proj.session, cfg.session);
        cfg.agent = lower(proj.agent, cfg.agent);
        if let Some(h) = proj.hours {
            cfg.hours = cfg.hours.min(h);
        }
        cfg.wake = waking(proj.wake.unwrap_or(true), cfg.wake);
        if let Some(w) = proj.wakes {
            cfg.wakes = cfg.wakes.min(w);
        }
    }
    cfg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_only_lowers_limits_and_turns_wake_off() {
        let mut op = TasksDeclared::default();
        assert!(op.set("on", "true", 1).is_ok());
        assert!(op.set("session", "4", 2).is_ok());
        assert!(op.set("agent", "2", 3).is_ok());
        assert!(op.set("wake", "true", 4).is_ok());
        let mut proj = TasksDeclared::default();
        assert!(proj.set("session", "8", 1).is_ok());
        assert!(proj.set("agent", "1", 2).is_ok());
        assert!(proj.set("wake", "false", 3).is_ok());
        let cfg = resolve(Some(op), &[proj], Sitting::Terminal);
        assert!(cfg.on);
        assert_eq!(cfg.session, 4, "project cannot raise session limit");
        assert_eq!(cfg.agent, 1, "project can lower agent limit");
        assert!(!cfg.wake, "project can turn wake off");
    }
}
