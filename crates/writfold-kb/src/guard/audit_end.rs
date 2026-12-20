//! `audit_until` (#713, RFC 2026-12-19-audit-ends): an audit rule names the
//! last day it audits (`YYYY-MM-DD`, UTC); the day after, it enforces. The
//! rule file is read without a clock (`kb lint` never compares the day with
//! today); a site reads the day from its own clock and asks the proved
//! [`writfold_core::guard::mode_at`]. A site that cannot tell the day
//! (a clock at or before the epoch) enforces. Parsing and the words are
//! tested; the decision is the kernel's.
use super::rules::Rule;
use crate::defs::{Check, Field};
use writfold_core::guard::{Mode, mode_at};

/// The day an audit ends: as written, and as a day number (days since
/// 1970-01-01).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct End {
    pub text: String,
    pub day: u32,
}

/// The day number of `YYYY-MM-DD`, `None` when it is not a calendar day
/// from 1970 on.
pub fn parse_day(text: &str) -> Option<u32> {
    let b = text.as_bytes();
    let digits = |r: std::ops::Range<usize>| -> Option<i64> {
        let s = text.get(r)?;
        s.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| s.parse().ok())?
    };
    if b.len() != 10 || b.get(4) != Some(&b'-') || b.get(7) != Some(&b'-') {
        return None;
    }
    let (y, m, d) = (digits(0..4)?, digits(5..7)?, digits(8..10)?);
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let long = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if y < 1970 || d < 1 || d > long {
        return None;
    }
    // Days from civil (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    u32::try_from(era * 146_097 + doe - 719_468).ok()
}

/// The site's day number from its clock, `None` when it cannot tell.
pub fn today(now: i64) -> Option<u32> {
    (now > 0).then(|| u32::try_from(now / 86_400).ok())?
}

/// The `audit_until` key beside `mode`: required with `mode = "audit"`,
/// refused without it. `None` is a fault, already reported.
pub fn read(c: &mut Check<'_>, mode: Option<Option<Mode>>) -> Option<Option<End>> {
    let audit = mode == Some(Some(Mode::Audit));
    match c.text("audit_until") {
        Field::Bad => None,
        Field::Absent if audit => {
            let why = "mode = \"audit\" needs audit_until: an audit rule states its end".to_owned();
            c.error("rule.audit-unbounded", None, why)
                .help("add audit_until = \"YYYY-MM-DD\", the last day it audits".into());
            None
        }
        Field::Absent => Some(None),
        Field::Got(v) if !audit => {
            let why = "audit_until is used with mode = \"audit\" only".to_owned();
            c.error("rule.audit-until-unused", Some(v.span), why)
                .help("remove it, or write mode = \"audit\"".into());
            None
        }
        Field::Got(v) => match parse_day(v.str()) {
            Some(day) => Some(Some(End {
                text: v.str().to_owned(),
                day,
            })),
            None => {
                let why = format!("audit_until {:?} is not a day (YYYY-MM-DD)", v.str());
                c.error("value.form", Some(v.span), why)
                    .label("a day as YYYY-MM-DD");
                None
            }
        },
    }
}

impl Rule {
    /// The rule as a site judges it on the day of `now`: an audit rule
    /// past its end enforces (`lapsed` says the day it ended), through its
    /// end it is unchanged.
    pub fn at(&self, now: i64) -> Rule {
        let mut rule = self.clone();
        let Some(end) = &self.audit_until else {
            return rule;
        };
        rule.mode = mode_at(self.mode, Some(end.day), today(now));
        if self.mode == Mode::Audit && rule.mode == Mode::Enforce {
            rule.lapsed = Some(end.text.clone());
        }
        rule
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_count_from_the_epoch_and_bad_days_do_not_parse() {
        assert_eq!(parse_day("1970-01-01"), Some(0));
        assert_eq!(parse_day("1970-01-02"), Some(1));
        assert_eq!(parse_day("2027-01-09"), Some(20_827));
        assert_eq!(parse_day("2024-02-29"), Some(19_782));
        for bad in [
            "2027-02-29",
            "2027-13-01",
            "2027-1-09",
            "2027/01/09",
            "1969-12-31",
            "x",
            "",
        ] {
            assert_eq!(parse_day(bad), None, "{bad}");
        }
        assert_eq!(today(0), None);
        assert_eq!(today(86_400 * 3 + 5), Some(3));
    }
}
