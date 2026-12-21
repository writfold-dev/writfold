//! UTC instants as seconds since the Unix epoch, and the lifetimes cited
//! against them (`<N>d`, `<N>h`, `none`). Only the forms the KB writes are
//! read: `YYYY-MM-DD`, optionally followed by `THH:MM[:SS]Z`. Pure: the
//! clock itself is the caller's.

/// Days since the epoch of a proleptic Gregorian date.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "only `parse` calls it, with the first ten bytes of a text split at `-`: a year of at most eight digits, month 1..=12, day 1..=31; no intermediate reaches 4e15"
)]
fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let shifted = (month + 9).rem_euclid(12);
    let of_year = (153 * shifted + 2).div_euclid(5) + day - 1;
    let of_era_days = of_era * 365 + of_era.div_euclid(4) - of_era.div_euclid(100) + of_year;
    era * 146_097 + of_era_days - 719_468
}

fn number(text: &str) -> Option<i64> {
    (!text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// The instant a KB timestamp names, or `None` when it is not one.
pub fn parse(text: &str) -> Option<i64> {
    let text = text.trim();
    let date = text.get(..10)?;
    let mut parts = date.split('-');
    let (year, month, day) = (
        number(parts.next()?)?,
        number(parts.next()?)?,
        number(parts.next()?)?,
    );
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // At most 4e10 days of an eight-digit year: the product fits.
    let seconds = days(year, month, day).checked_mul(86_400)?;
    let rest = text.get(10..)?;
    if rest.is_empty() {
        return Some(seconds);
    }
    let clock = rest.strip_prefix('T')?.strip_suffix('Z')?;
    let mut fields = clock.split(':');
    let hours = number(fields.next()?)?;
    let minutes = number(fields.next()?)?;
    let secs = fields.next().map_or(Some(0), number)?;
    if fields.next().is_some() || hours > 23 || minutes > 59 || secs > 60 {
        return None;
    }
    // Hours, minutes and seconds are bounded above (23, 59, 60).
    let clock_secs = hours
        .checked_mul(3600)?
        .checked_add(minutes.checked_mul(60)?)?
        .checked_add(secs)?;
    seconds.checked_add(clock_secs)
}

/// A time-to-live: `<N>d`, `<N>h`, or `none` (never expires).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Ttl {
    Never,
    Seconds(i64),
}

pub fn ttl(text: Option<&str>) -> Option<Ttl> {
    let text = text.map(str::trim).unwrap_or("none");
    if text.is_empty() || text == "none" {
        return Some(Ttl::Never);
    }
    let unit = text.chars().last()?;
    let count = number(text.strip_suffix(unit)?)?;
    match unit {
        'd' => Some(Ttl::Seconds(count.checked_mul(86_400)?)),
        'h' => Some(Ttl::Seconds(count.checked_mul(3600)?)),
        _ => None,
    }
}

/// `YYYY-MM-DDTHH:MM:SSZ` for an instant (the form checkpoint headings,
/// run IDs and manifests use).
pub fn stamp(at: i64) -> String {
    let (days, secs) = (at.div_euclid(86_400), at.rem_euclid(86_400));
    let (year, month, day) = civil(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        secs.div_euclid(3600),
        secs.rem_euclid(3600).div_euclid(60),
        secs.rem_euclid(60)
    )
}

/// `YYYY-MM-DD` (UTC) for an instant.
pub fn date(at: i64) -> String {
    stamp(at).get(..10).unwrap_or_default().to_owned()
}

/// The proleptic Gregorian date of a day count since the epoch.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "`days` is an i64 of seconds over 86 400 (at most 1.1e14), so every intermediate stays under 1e17"
)]
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let of_era = z - era * 146_097;
    let year_of_era = (of_era - of_era.div_euclid(1460) + of_era.div_euclid(36_524)
        - of_era.div_euclid(146_096))
    .div_euclid(365);
    let of_year =
        of_era - (365 * year_of_era + year_of_era.div_euclid(4) - year_of_era.div_euclid(100));
    let shifted = (5 * of_year + 2).div_euclid(153);
    let day = of_year - (153 * shifted + 2).div_euclid(5) + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::{Ttl, parse, stamp, ttl};

    #[test]
    fn stamps_round_trip() {
        for at in [0, 951_868_800, 1_794_393_005, 1_709_164_800, 4_107_542_399] {
            assert_eq!(parse(&stamp(at)), Some(at), "{at}");
        }
        assert_eq!(stamp(1_794_393_005), "2026-11-11T10:30:05Z");
    }

    #[test]
    fn dates_and_ttls() {
        assert_eq!(parse("1970-01-01"), Some(0));
        assert_eq!(parse("2000-03-01"), Some(951_868_800));
        assert_eq!(parse("2026-11-11T10:30Z"), Some(1_794_393_000));
        assert_eq!(parse("2026-11-11T10:30:05Z"), Some(1_794_393_005));
        assert_eq!(parse("2026-13-01"), None);
        assert_eq!(parse("soon"), None);
        assert_eq!(ttl(Some("30d")), Some(Ttl::Seconds(2_592_000)));
        assert_eq!(ttl(None), Some(Ttl::Never));
        assert_eq!(ttl(Some("3w")), None);
        assert_eq!(ttl(Some("12h")), Some(Ttl::Seconds(43_200)));
    }
}
