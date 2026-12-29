//! The operator's date at a time: what a response is recorded under, written
//! then, so a later change of time zone moves no old day.
use std::{
    process::Command,
    sync::atomic::{AtomicI64, AtomicU64, Ordering},
    time::Duration,
};
use writfold_runtime::process::{self, TailLimits, TailedEnd};

/// The zone as last asked, for what must start no program: a paint.
static ZONE: AtomicI64 = AtomicI64::new(0);
/// When it was asked; 0 before the first time.
static ASKED: AtomicU64 = AtomicU64::new(0);
/// The least seconds between two questions for [`ZONE`].
const AGAIN: u64 = 600;

/// Bounds for one `date` invocation (#1678).
const DATE_LIMITS: TailLimits = TailLimits {
    tail: 4096,
    timeout: Duration::from_secs(5),
    grace: Duration::from_secs(1),
};

/// Ask [`zone`] for [`known_zone`], unless that was done lately. It starts a
/// program, so it is never called from a paint.
pub fn learn_zone() {
    let now = crate::auth::now();
    let asked = ASKED.load(Ordering::Relaxed);
    if asked == 0 || now.saturating_sub(asked) >= AGAIN {
        ZONE.store(zone(now), Ordering::Relaxed);
        ASKED.store(now, Ordering::Relaxed);
    }
}

/// The zone [`learn_zone`] last had; UTC before it was asked.
pub fn known_zone() -> i64 {
    ZONE.load(Ordering::Relaxed)
}

fn ask_date(args: &[&str], input: &[u8]) -> Option<String> {
    let mut cmd = Command::new("date");
    cmd.args(args).env("LC_ALL", "C");
    let ran = process::run_bounded(&mut cmd, input, DATE_LIMITS, &|| false).ok()?;
    (ran.end == TailedEnd::Exited(0))
        .then(|| String::from_utf8(ran.stdout.bytes).ok())
        .flatten()
}

/// `2026-12-22`, in the operator's time zone, asked of `date`; in UTC where
/// that cannot be had.
pub fn local(at: u64) -> String {
    let stamp = format!("@{at}");
    let said = ask_date(&["-d", &stamp, "+%F"], &[])
        .map(|text| text.trim().to_owned())
        .filter(|day| day.len() == 10);
    said.unwrap_or_else(|| writfold_kb::time::date(i64::try_from(at).unwrap_or(i64::MAX)))
}

/// The operator's seconds east of UTC at `at`, asked of `date`; none where
/// that cannot be had, and times are then said in UTC.
pub fn zone(at: u64) -> i64 {
    let stamp = format!("@{at}");
    ask_date(&["-d", &stamp, "+%z"], &[])
        .and_then(|text| offset(text.trim()))
        .unwrap_or(0)
}

/// Format many Unix timestamps in one bounded `date -f -` call (#1678).
pub fn format_many(seconds: &[i64], format: &str) -> Option<Vec<String>> {
    let asked: String = seconds.iter().map(|at| format!("@{at}\n")).collect();
    let mut cmd = Command::new("date");
    cmd.args(["-f", "-", format]).env("LC_ALL", "C");
    let limits = TailLimits {
        tail: 256 * 1024,
        ..DATE_LIMITS
    };
    let ran = process::run_bounded(&mut cmd, asked.as_bytes(), limits, &|| false).ok()?;
    let text = (ran.end == TailedEnd::Exited(0))
        .then(|| String::from_utf8(ran.stdout.bytes).ok())
        .flatten()?;
    Some(text.lines().map(str::to_owned).collect())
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
