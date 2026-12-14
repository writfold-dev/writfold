//! The same effective observation feeds accounting and detail. Hold at most
//! five details, even when every citation is stale.
use crate::emit::{More, Row};
use crate::error::Result;
use crate::session::Session;
use crate::stale::{Cite, effective::Shown};
use crate::verbs::stale;
use writfold_core::verdict::Verdict;

pub(super) const LIMIT: usize = 5;

pub(super) struct Detail {
    pub cite: Cite,
    shown: Option<Shown>,
    pub verdict: Option<Verdict>,
}

impl Detail {
    pub fn read(session: &Session<'_>, cite: Cite) -> Self {
        let mut shown = session.shown(&cite).unwrap_or_else(|_| {
            Some(Shown {
                verdict: "unverifiable".into(),
                head: None,
                moved: Default::default(),
                recorded: None,
            })
        });
        let verdict = shown.as_mut().map(|s| {
            let verdict = crate::revision::named(&s.verdict);
            if verdict == Verdict::Unverifiable {
                s.verdict = "unverifiable".into();
            }
            verdict
        });
        Self {
            cite,
            shown,
            verdict,
        }
    }

    fn name(&self) -> &str {
        self.shown.as_ref().map_or("unchecked", |s| &s.verdict)
    }

    /// Stable severity order: earlier decision occurrences precede dossier
    /// occurrences of the same severity. Misses are counted, not shown.
    pub fn select(self, selected: &mut Vec<Self>) {
        if matches!(self.verdict, None | Some(Verdict::Fresh)) {
            return;
        }
        let severity = stale::severity(self.name());
        let before = selected.partition_point(|d| stale::severity(d.name()) <= severity);
        if before < LIMIT {
            selected.insert(before, self);
            selected.truncate(LIMIT);
        }
    }

    fn row(&self) -> Row {
        stale::verdict_row(
            &self.cite.path,
            self.cite.line,
            &self.cite.raw,
            self.name(),
            self.shown.as_ref().and_then(|s| s.head.as_deref()),
            self.shown
                .as_ref()
                .map(|s| s.moved.clone())
                .unwrap_or_default(),
        )
    }

    pub fn context(&self) -> Row {
        let mut row = self.row();
        if let Some(r) = self.shown.as_ref().and_then(|s| s.recorded.as_ref()) {
            stale::label(&mut row, r);
        }
        row
    }

    pub fn why(&self, session: &Session<'_>, row: &mut Row) -> Result<()> {
        let mut detail = self.row();
        if self.verdict == Some(Verdict::Fresh) {
            detail.flags.clear();
        }
        let mut text = format!("{} [{}]", detail.id, self.name());
        if let Some(r) = self.shown.as_ref().and_then(|s| s.recorded.as_ref()) {
            detail.flags.push("recorded".into());
            text.push_str(&format!(" recorded {} in {}", r.checked_at, r.path));
        }
        row.more.push(More {
            label: "cite",
            text,
            path: detail.path,
            line: detail.line,
            flags: detail.flags,
            ..More::default()
        });
        row.more
            .extend(crate::revision::lines(session, &self.cite, self.name())?);
        Ok(())
    }
}
