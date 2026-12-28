//! UTC instants as seconds since the Unix epoch, for `seen + ttl` and
//! `verified_at + ttl`. The parsing and printing are `writfold_sources::instant`;
//! this module adds the clock and the expiry rule.

use writfold_core::verdict::{Observed, Verdict, observed};
pub use writfold_sources::instant::{Ttl, date, parse, stamp, ttl};

/// What an asset's `verified_at` and `ttl` say (#942).
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Aged {
    /// No `verified_at`: there is nothing to judge.
    NotJudged,
    Fresh,
    Past,
    /// A value could not be read, and why.
    Unverifiable(String),
}

/// An asset is judged by the rule of a time citation, [`observed`]: a
/// lifetime that cannot be read is unverifiable, never fresh.
pub fn aged(verified: Option<&str>, ttl_text: Option<&str>, now: i64) -> Aged {
    let Some(verified) = verified else {
        return Aged::NotJudged;
    };
    let verdict = observed(Observed::Timed(expired(verified, ttl_text, now)));
    if verdict == Verdict::Expired {
        Aged::Past
    } else if verdict == Verdict::Fresh {
        Aged::Fresh
    } else if parse(verified).is_none() {
        Aged::Unverifiable(format!("verified_at {verified:?} is not a date"))
    } else {
        let ttl = ttl_text.unwrap_or_default();
        Aged::Unverifiable(format!("ttl {ttl:?} is not <N>d, <N>h or none"))
    }
}

/// Seconds since the epoch, now.
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// Whether `observed + ttl` lies strictly before `now`, over the integers
/// ([`writfold_core::verdict::expired`]). `None` when either value cannot
/// be read.
pub fn expired(observed: &str, ttl_text: Option<&str>, now: i64) -> Option<bool> {
    let at = parse(observed)?;
    match ttl(ttl_text)? {
        Ttl::Never => Some(false),
        Ttl::Seconds(seconds) => Some(writfold_core::verdict::expired(now, at, seconds)),
    }
}

/// `7d`, `36h`, `90m` or `45s` in seconds.
pub fn age(text: &str) -> Option<i64> {
    let unit = match text.chars().last()? {
        'd' => 86_400,
        'h' => 3_600,
        'm' => 60,
        's' => 1,
        _ => return None,
    };
    let n: i64 = text.get(..text.len() - 1)?.parse().ok()?;
    (n >= 0).then(|| n.checked_mul(unit)).flatten()
}

/// A wait in words: `100 s`, or `500 ms` below a second.
pub fn span(wait: std::time::Duration) -> String {
    match wait.as_secs() {
        0 => format!("{} ms", wait.as_millis()),
        secs => format!("{secs} s"),
    }
}

#[cfg(test)]
mod tests {
    use super::expired;

    #[test]
    fn expiry_follows_the_ttl() {
        let now = 86_400 * 31;
        assert_eq!(expired("1970-01-01", Some("30d"), now), Some(true));
        assert_eq!(expired("1970-01-01", Some("31d"), now), Some(false));
    }
}
