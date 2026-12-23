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
    // `of_era` is in 0..146_097 and `era` within i64 by 146_097, so nothing
    // below saturates; every `div_euclid` is of a number not below 0, where
    // it is `/`.
    let year_of_era = of_era
        .saturating_sub(of_era.div_euclid(1_460))
        .saturating_add(of_era.div_euclid(36_524))
        .saturating_sub(of_era.div_euclid(146_096))
        .div_euclid(365);
    let before = year_of_era
        .saturating_mul(365)
        .saturating_add(year_of_era.div_euclid(4))
        .saturating_sub(year_of_era.div_euclid(100));
    let of_year = of_era.saturating_sub(before);
    let shifted_month = of_year.saturating_mul(5).saturating_add(2).div_euclid(153);
    let month_start = shifted_month.saturating_mul(153).saturating_add(2);
    let date = of_year
        .saturating_sub(month_start.div_euclid(5))
        .saturating_add(1);
    let month = if shifted_month < 10 {
        shifted_month.saturating_add(3)
    } else {
        shifted_month.saturating_sub(9)
    };
    let year = year_of_era
        .saturating_add(era.saturating_mul(400))
        .saturating_add(i64::from(month <= 2));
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
