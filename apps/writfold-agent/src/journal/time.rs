//! Wall-clock UTC RFC-3339 timestamps (`at`) on journal lines (#920).
//!
//! Stamped to the second (`YYYY-MM-DDTHH:MM:SSZ`) on `prompt`, `calls`,
//! `returned`, `usage`, and `done` lines. The engine never reads `at`.
use std::time::{SystemTime, UNIX_EPOCH};
use writfold_harness::{event::Event, id::AgentId};

/// Current UTC wall-clock time in seconds since Unix epoch.
pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |dur| dur.as_secs())
}

/// Whether `event` carries a wall-clock `at` timestamp on its journal line.
pub fn should_stamp(event: &Event) -> bool {
    matches!(
        event,
        Event::Prompt { .. }
            | Event::ModelCall { .. }
            | Event::ModelCalls { .. }
            | Event::ToolReturned { .. }
            | Event::ModelUsage { .. }
            | Event::ModelDone { .. }
    )
}

/// Format UTC Unix seconds as RFC-3339 to the second (`YYYY-MM-DDTHH:MM:SSZ`).
/// Uses Howard Hinnant's civil-from-days algorithm (pure integer math).
pub fn format_utc(secs: u64) -> String {
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let sec = rem % 60;
    let (year, month, day) = civil_from_days(i64::try_from(days).unwrap_or(0));
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}Z")
}

/// Parse an RFC-3339 UTC second timestamp (`YYYY-MM-DDTHH:MM:SSZ`) into Unix seconds.
pub fn parse_utc(text: &str) -> Option<u64> {
    let bytes = text.as_bytes();
    if bytes.len() != 20
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
        || bytes[19] != b'Z'
    {
        return None;
    }
    let year: i64 = text.get(0..4)?.parse().ok()?;
    let month: u32 = text.get(5..7)?.parse().ok()?;
    let day: u32 = text.get(8..10)?.parse().ok()?;
    let hour: u64 = text.get(11..13)?.parse().ok()?;
    let min: u64 = text.get(14..16)?.parse().ok()?;
    let sec: u64 = text.get(17..19)?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || min > 59 || sec > 59 {
        return None;
    }
    let days = days_from_civil(year, month, day);
    let days_u = u64::try_from(days).ok()?;
    // Round-trip verify date validity (rejects e.g. 2026-02-30).
    if civil_from_days(days) != (year, month, day) {
        return None;
    }
    Some(
        days_u
            .saturating_mul(86_400)
            .saturating_add(hour.saturating_mul(3_600))
            .saturating_add(min.saturating_mul(60))
            .saturating_add(sec),
    )
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = u64::try_from(z - era * 146_097).unwrap_or(0);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = i64::try_from(yoe).unwrap_or(0) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (
        year,
        u32::try_from(m).unwrap_or(1),
        u32::try_from(d).unwrap_or(1),
    )
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let d = i64::from(day);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Session and request wall-clock durations derived from journal `at` lines (#920).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Durations {
    /// Total wall-clock span from the earliest `at` to the latest `at`.
    pub session_s: Option<u64>,
    /// Sum of wall-clock durations between consecutive main request boundaries.
    pub requests_s: Option<u64>,
    /// Number of main requests with an `at` timestamp.
    pub timed_requests: usize,
}

/// Compute session and request durations from `read`'s stamped lines.
pub fn durations(read: &super::Read) -> Durations {
    let mut earliest: Option<u64> = None;
    let mut latest: Option<u64> = None;
    let mut last_main_at: Option<u64> = None;
    let mut req_sum: Option<u64> = None;
    let mut timed_requests = 0usize;
    for (row, stamp) in read.rows.iter().zip(&read.stamps) {
        let Some(at) = stamp.at else { continue };
        earliest = Some(earliest.map_or(at, |prev| prev.min(at)));
        latest = Some(latest.map_or(at, |prev| prev.max(at)));
        if let super::Line::Applied(event) = row {
            match event {
                Event::Prompt { agent, .. } if *agent == AgentId::MAIN => {
                    last_main_at = Some(at);
                }
                Event::ModelUsage { agent, .. } if *agent == AgentId::MAIN => {
                    timed_requests = timed_requests.saturating_add(1);
                    if let Some(prev) = last_main_at {
                        let delta = at.saturating_sub(prev);
                        req_sum = Some(req_sum.unwrap_or(0).saturating_add(delta));
                    }
                    last_main_at = Some(at);
                }
                Event::ToolReturned { .. }
                | Event::ModelDone {
                    agent: AgentId::MAIN,
                } => {
                    last_main_at = Some(at);
                }
                _ => {}
            }
        }
    }
    let session_s = earliest.zip(latest).map(|(lo, hi)| hi.saturating_sub(lo));
    Durations {
        session_s,
        requests_s: req_sum,
        timed_requests,
    }
}

/// Format a duration in seconds as `12s`, `1m 5s`, or `1h 2m 3s`.
pub fn format_duration(secs: u64) -> String {
    let hours = secs / 3_600;
    let mins = (secs % 3_600) / 60;
    let rem = secs % 60;
    if hours > 0 {
        format!("{hours}h {mins}m {rem}s")
    } else if mins > 0 {
        format!("{mins}m {rem}s")
    } else {
        format!("{rem}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_rfc3339_round_trips_key_dates() {
        for (secs, text) in [
            (0, "1970-01-01T00:00:00Z"),
            (86_399, "1970-01-01T23:59:59Z"),
            (951_782_400, "2000-02-29T00:00:00Z"),
            (1_735_689_599, "2024-12-31T23:59:59Z"),
            (1_798_650_900, "2026-12-30T17:15:00Z"),
        ] {
            assert_eq!(format_utc(secs), text);
            assert_eq!(parse_utc(text), Some(secs));
        }
        assert_eq!(parse_utc("2026-02-30T00:00:00Z"), None);
        assert_eq!(parse_utc("not-a-timestamp"), None);
    }

    #[test]
    fn format_duration_renders_units() {
        assert_eq!(format_duration(0), "0s");
        assert_eq!(format_duration(45), "45s");
        assert_eq!(format_duration(65), "1m 5s");
        assert_eq!(format_duration(3_665), "1h 1m 5s");
    }
}
