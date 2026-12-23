//! The operator's date at a time: what a response is recorded under, written
//! then, so a later change of time zone moves no old day.
use std::process::{Command, Stdio};

/// `2026-12-22`, in the operator's time zone, asked of `date`; in UTC where
/// that cannot be had.
pub fn local(at: u64) -> String {
    let asked = Command::new("date")
        .args(["-d", &format!("@{at}"), "+%F"])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let said = (asked.ok())
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|text| text.trim().to_owned())
        .filter(|day| day.len() == 10);
    said.unwrap_or_else(|| writfold_kb::time::date(i64::try_from(at).unwrap_or(i64::MAX)))
}

/// The operator's seconds east of UTC at `at`, asked of `date`; none where
/// that cannot be had, and times are then said in UTC.
pub fn zone(at: u64) -> i64 {
    let asked = Command::new("date")
        .args(["-d", &format!("@{at}"), "+%z"])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let said = (asked.ok())
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok());
    said.and_then(|text| offset(text.trim())).unwrap_or(0)
}

/// `+0530` in seconds.
fn offset(text: &str) -> Option<i64> {
    let (sign, digits) = text.split_at_checked(1)?;
    let sign = match sign {
        "+" => 1,
        "-" => -1,
        _ => return None,
    };
    let number: i64 = digits.parse().ok().filter(|_| digits.len() == 4)?;
    Some(sign * (number / 100 * 3_600 + number % 100 * 60))
}
