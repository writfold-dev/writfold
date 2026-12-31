//! What a view reads of the record: the sums by day for the last 52 weeks,
//! the sums by model over the whole record, the first day recorded and what
//! could not be counted.
use super::{
    fold::{lines, months},
    line::Line,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
};
use writfold_harness::event::Stated;

/// The days of 52 weeks.
const SPAN: i64 = 52 * 7;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sums {
    pub requests: u64,
    /// Of them, those with no usage report.
    pub unreported: u64,
    pub input: u64,
    pub cached: u64,
    pub output: u64,
}

impl Sums {
    fn add(&mut self, line: &Line) {
        let of = |sum: &mut u64, more: u64| *sum = sum.saturating_add(more);
        of(&mut self.requests, line.requests());
        of(&mut self.unreported, line.unreported);
        of(&mut self.input, line.input.unwrap_or(0));
        of(&mut self.cached, line.cached.unwrap_or(0));
        of(&mut self.output, line.output.unwrap_or(0));
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Model {
    pub provider: String,
    pub sums: Sums,
    pub days: BTreeSet<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Read {
    /// The days of the last 52 weeks that have a response.
    pub days: BTreeMap<String, Sums>,
    /// Today's request counts per provider (#1126).
    pub today_providers: BTreeMap<String, u64>,
    /// Every model of the whole record.
    pub models: BTreeMap<String, Model>,
    /// The first day recorded.
    pub first: Option<String>,
    /// The lines that were cut and could not be read.
    pub torn: u64,
    /// The newest limits stated, by sign-in.
    pub stated: BTreeMap<String, Stated>,
}

/// The first day of the 52 weeks that end with `today`.
fn since(today: &str) -> Option<String> {
    let at = writfold_kb::time::parse(today)?;
    Some(writfold_kb::time::date(at - (SPAN - 1) * 86_400))
}

impl Read {
    fn count(&mut self, line: &Line, since: &str, today: &str) {
        if self.first.as_ref().is_none_or(|first| line.day < *first) {
            self.first = Some(line.day.clone());
        }
        if *line.day >= *since {
            self.days.entry(line.day.clone()).or_default().add(line);
        }
        if line.day == today {
            let entry = self
                .today_providers
                .entry(line.provider.clone())
                .or_default();
            *entry = entry.saturating_add(line.requests());
        }
        let key = if line.provider.is_empty()
            || line.provider == crate::auth::OPENAI.id
            || line.model.starts_with(&format!("{}/", line.provider))
        {
            line.model.clone()
        } else {
            format!("{}/{}", line.provider, line.model)
        };
        let model = self.models.entry(key).or_default();
        if model.provider.is_empty() {
            model.provider.clone_from(&line.provider);
        }
        model.sums.add(line);
        model.days.insert(line.day.clone());
        let said = (line.stated.as_ref())
            .and_then(|windows| crate::journal::stated::read(Some(line.at), windows));
        if let Some(said) = said
            && (self.stated.get(&line.via)).is_none_or(|held| held.at <= said.at)
        {
            self.stated.insert(line.via.clone(), said);
        }
    }
}

/// The whole record in `dir`, as of `today`. No record yet is an empty one.
pub fn read(dir: &Path, today: &str) -> io::Result<Read> {
    let mut read = Read::default();
    let since = since(today).unwrap_or_default();
    let found = match months(dir) {
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Ok(read),
        found => found?,
    };
    for month in found {
        let text = std::fs::read(dir.join(format!("{month}.jsonl")))?;
        let Some((all, cut)) = lines(&String::from_utf8_lossy(&text)) else {
            continue;
        };
        read.torn = read.torn.saturating_add(cut);
        all.iter().for_each(|line| read.count(line, &since, today));
    }
    Ok(read)
}
