//! UTC instants as seconds since the Unix epoch, for `seen + ttl` and
//! `verified_at + ttl`. The parsing and printing are `writfold_sources::instant`;
//! this module adds the clock and the expiry rule.

pub use writfold_sources::instant::{Ttl, date, parse, stamp, ttl};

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
