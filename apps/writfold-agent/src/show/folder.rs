//! Incremental session folder and file entry point fed by [`StreamReader`]
//! (#1406, #1082, #1843).
use super::fold::State;
use super::model::Report;
use crate::journal::{
    Refused,
    fate::Fate,
    stamp::Build,
    stream::{StreamItem, StreamReader},
};
use std::path::Path;
use writfold_harness::turn::Ended;

/// Incremental session folder fed by [`StreamReader`] (#1406, #1082).
pub struct SessionFolder(State);

impl SessionFolder {
    pub fn new() -> Self {
        Self(State::new())
    }

    pub fn push(&mut self, item: &StreamItem) {
        match item {
            StreamItem::Line { at, line, .. } => {
                self.0.stream.note_at(*at);
                self.0.step_row(line);
            }
            StreamItem::Skipped { .. } => {
                self.0.stream.skipped_unknown = self.0.stream.skipped_unknown.saturating_add(1);
            }
            StreamItem::Gap { .. } | StreamItem::Live => {}
        }
    }

    pub fn rows(&self) -> &[String] {
        &self.0.stream.rows
    }

    pub fn fates(&self) -> &[(usize, Fate)] {
        &self.0.stream.fates
    }

    pub fn ended(&self) -> Option<Ended> {
        self.0.stream.ended
    }

    pub fn total_requests(&self) -> usize {
        let kids: usize = self
            .0
            .children
            .values()
            .map(|c| c.counters.usage.requests)
            .sum();
        self.0.parent.requests.saturating_add(kids)
    }

    pub fn total_tokens(&self) -> u64 {
        let mut sum = self
            .0
            .parent
            .input
            .unwrap_or(0)
            .saturating_add(self.0.parent.output.unwrap_or(0));
        for c in self.0.children.values() {
            sum = sum
                .saturating_add(c.counters.usage.input.unwrap_or(0))
                .saturating_add(c.counters.usage.output.unwrap_or(0));
        }
        sum
    }

    pub fn finish(self, builds: &[Option<Build>]) -> Report {
        self.0.finish(builds)
    }
}

/// Fold all `#1843` fleet counters directly from `path` via [`StreamReader`].
pub fn fold_path(path: &Path) -> Result<Report, String> {
    let err = |why: Refused| match why {
        Refused::Damaged(line, why) => format!("journal damaged at line {line}: {why}"),
        other => other.to_string(),
    };
    let mut reader = StreamReader::open(path).map_err(err)?;
    let items = reader.read_past().map_err(err)?;
    let mut folder = SessionFolder::new();
    for item in &items {
        folder.push(item);
    }
    Ok(folder.finish(reader.builds()))
}
