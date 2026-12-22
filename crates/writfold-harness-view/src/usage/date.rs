//! Days since 1 January 1970 as a calendar says them.

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The year, month (from 1) and day of the month (Howard Hinnant's
/// `civil_from_days`).
pub(super) fn civil(day: i64) -> (i64, u32, u32) {
    let shifted = day.saturating_add(719_468);
    let era = shifted.div_euclid(146_097);
    let of_era = shifted.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * of_year + 2) / 153;
    let date = of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let small = |n: i64| u32::try_from(n).unwrap_or(1);
    (year, small(month), small(date))
}

/// The Monday of the week `day` is in.
pub(super) fn monday(day: i64) -> i64 {
    // 1 January 1970 was a Thursday.
    day.saturating_sub(day.saturating_add(3).rem_euclid(7))
}

pub(super) fn month(day: i64) -> &'static str {
    let at = usize::try_from(civil(day).1.saturating_sub(1)).unwrap_or(0);
    MONTHS.get(at).copied().unwrap_or("Jan")
}

/// `16 Dec`.
pub(super) fn short(day: i64) -> String {
    format!("{} {}", civil(day).2, month(day))
}

/// `22 Dec 2026`.
pub(super) fn long(day: i64) -> String {
    format!("{} {}", short(day), civil(day).0)
}
