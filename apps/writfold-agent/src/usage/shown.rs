//! The record as the screen is told it: dates become counts of days, and
//! where it is kept is said as the operator would type it.
use super::read::{self, Read};
use std::{collections::BTreeMap, path::Path};
use writfold_harness_view::usage::{ByModel, Day, Past, Record};

/// Days since 1 January 1970 of `2026-12-22`.
fn number(day: &str) -> Option<i64> {
    Some(writfold_kb::time::parse(day)?.div_euclid(86_400))
}

/// `dir` with the home folder written `~`.
fn typed(dir: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| dir.strip_prefix(home).ok()) {
        Some(rest) => format!("~/{}", rest.display()),
        None => dir.display().to_string(),
    }
}

fn past(read: Read, today: &str, kept: String) -> Past {
    let days: BTreeMap<i64, Day> = (read.days.iter())
        .filter_map(|(day, sums)| {
            let held = Day {
                tokens: sums.input.saturating_add(sums.output),
                requests: sums.requests,
            };
            Some((number(day)?, held))
        })
        .collect();
    let unreported = (read.models.values()).fold(0_u64, |sum, model| {
        sum.saturating_add(model.sums.unreported)
    });
    let models = (read.models.into_iter())
        .map(|(name, model)| ByModel {
            provider: model.provider,
            name,
            requests: model.sums.requests,
            days: model.days.len() as u64,
            input: model.sums.input,
            cached: model.sums.cached,
            output: model.sums.output,
        })
        .collect();
    let today_providers = read
        .today_providers
        .into_iter()
        .map(|(id, count)| {
            let name = crate::providers::by_id(&id).map_or(id, |row| row.name.to_owned());
            (name, count)
        })
        .collect();
    Past {
        today: number(today).unwrap_or(0),
        days,
        first: read.first.as_deref().and_then(number),
        models,
        unreported,
        torn: read.torn,
        kept,
        stated: read.stated,
        today_providers,
    }
}

/// The record in `dir` as of `today`.
pub fn shown(dir: &Path, today: &str) -> Record {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
    match read::read(dir, today) {
        Ok(read) => Record::Read(past(read, today, typed(dir, home.as_deref()))),
        Err(why) => Record::Unreadable(why.to_string()),
    }
}
