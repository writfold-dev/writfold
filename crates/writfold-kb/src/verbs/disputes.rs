//! One bounded relationship scan for the live decision groups (#139).
//! Keep every finding for the kernel, but at most five details per group.
mod endpoint;
mod relation;

use super::impact;
use crate::emit::{Answer, More};
use crate::index::IndexState;
use crate::session::Session;
use crate::workspace::GitTool;
use endpoint::Endpoint;
use relation::Relation;
use std::collections::HashMap;
use std::rc::Rc;
use writfold_core::conflict::{self, Finding, Notice};
use writfold_core::guard::Fact;

const DETAILS: usize = 5;
const FILES: &str = "SELECT path FROM files
    WHERE path >= 'inventory/relationships/' AND path < 'inventory/relationships0'
    AND kind = 'relationship' ORDER BY path LIMIT ?1";

struct Selected {
    priority: u8,
    slot: usize,
    detail: More,
}

#[derive(Default)]
struct Scan {
    sites: HashMap<String, Vec<Selected>>,
    all: Vec<Notice>,
    cut: Option<String>,
    omitted: Option<String>,
}

impl Scan {
    fn record(&mut self, link: &Relation, left: &Endpoint, right: &Endpoint) {
        let (finding, reason) = link.assess(left, right);
        for (id, outgoing, other) in [(&link.from, true, right), (&link.to, false, left)] {
            if !outgoing && link.from.trim() == link.to.trim() {
                continue;
            }
            let Some(selected) = self.sites.get_mut(id.trim()) else {
                continue;
            };
            let slot = self.all.len();
            self.all.push(Notice {
                finding,
                shown: false,
            });
            let (priority, result) = match finding {
                Finding::Declared => (0, "declared"),
                Finding::Unknown => (1, "unknown"),
                Finding::Inferred => (2, "inferred"),
                Finding::Out => continue,
            };
            // Ties keep the scan's path order, even when displaced later.
            let at = selected.partition_point(|entry| entry.priority <= priority);
            selected.insert(
                at,
                Selected {
                    priority,
                    slot,
                    detail: link.detail(result, outgoing, other, reason),
                },
            );
            if selected.len() > DETAILS
                && let Some(lost) = selected.pop()
            {
                self.omitted.get_or_insert_with(|| format!(
                    "conflict detail limit ({DETAILS}) for {id:?}; inspect the relationship files in Git, including {:?}",
                    lost.detail.path.as_deref().unwrap_or_default()
                ));
            }
        }
    }

    fn scan(&mut self, session: &Session<'_>, limit: usize) -> rusqlite::Result<()> {
        if matches!(session.index, IndexState::Behind(_)) {
            self.cut = Some("index behind; retry after the index refreshes".into());
            return Ok(());
        }
        let tool = session.at.as_ref().and_then(|_| GitTool::locate().ok());
        let historical = tool.as_ref().and_then(|tool| tool.admit().ok());
        let git = session.git.as_ref().or(historical.as_ref());
        let mut cache = HashMap::new();
        let mut end = |id: &str| {
            let found = cache
                .entry(id.to_owned())
                .or_insert_with(|| Rc::new(Endpoint::read(session, git, id)));
            Rc::clone(found)
        };
        let mut statement = session.conn.prepare_cached(FILES)?;
        let lookahead = i64::try_from(limit.saturating_add(1)).unwrap_or(i64::MAX);
        let files = statement.query_map([lookahead], |row| row.get::<_, String>(0))?;
        for (n, file) in files.enumerate() {
            let path = file?;
            if n == limit {
                self.cut.get_or_insert_with(|| format!(
                    "work limit before {path:?}; retry by exact decision ID with WRITFOLD_KB_WORK={}",
                    limit.saturating_mul(2)
                ));
                break;
            }
            let link = match relation::read(session, &path) {
                Ok(Some(link)) => link,
                Ok(None) => continue,
                Err(reason) => {
                    self.cut.get_or_insert_with(|| {
                        format!("{reason} at {path:?}; check the source and rebuild the index")
                    });
                    continue;
                }
            };
            if !self.sites.contains_key(link.from.trim())
                && !self.sites.contains_key(link.to.trim())
            {
                if link.from.is_empty() || link.to.is_empty() {
                    self.cut.get_or_insert_with(|| {
                        format!("unclassifiable endpoints at {path:?}; check the source")
                    });
                }
                continue;
            }
            if link.from.trim() == link.to.trim() {
                let same = Endpoint::unknown("self link");
                self.record(&link, &same, &same);
                continue;
            }
            let (left, right) = (end(&link.from), end(&link.to));
            if left.limited || right.limited {
                self.cut.get_or_insert_with(|| {
                    format!("endpoint exceeds 4 MiB at {path:?}; inspect the decisions in Git")
                });
            }
            self.record(&link, &left, &right);
        }
        Ok(())
    }

    fn finish(mut self, answer: &mut Answer) {
        for row in &mut answer.rows {
            for selected in self.sites.remove(&row.id).unwrap_or_default() {
                if let Some(notice) = self.all.get_mut(selected.slot) {
                    notice.shown = true;
                    row.disputes.push(notice.finding);
                    row.more.push(selected.detail);
                }
            }
        }
        let cut = self.cut.is_some();
        let report = conflict::report(&self.all, cut);
        answer.flagged |= report.found == Fact::Met;
        answer.partial |= report.partial;
        let count = |finding| self.all.iter().filter(|n| n.finding == finding).count();
        let omitted = self
            .all
            .iter()
            .filter(|n| !n.shown && n.finding != Finding::Out)
            .count();
        for (name, value) in [
            ("conflicts", count(Finding::Declared)),
            ("conflict_unknown", count(Finding::Unknown)),
            ("conflict_inferred", count(Finding::Inferred)),
            ("conflict_omitted", omitted),
            ("conflict_cut", usize::from(cut)),
        ] {
            if value != 0 {
                answer.counts.push((name, value));
            }
        }
        if let Some(reason) = self.cut {
            answer
                .notes
                .push(format!("conflict scan incomplete: {reason}"));
        }
        answer.notes.extend(self.omitted);
    }
}

/// Called before secondary rows, neighbours and paging, only for live decisions.
pub(super) fn attach(session: &Session<'_>, answer: &mut Answer) {
    if answer.rows.is_empty() {
        return;
    }
    let mut scan = Scan::default();
    for row in &answer.rows {
        scan.sites.insert(row.id.clone(), Vec::new());
    }
    if scan.scan(session, impact::work()).is_err() {
        scan.cut.get_or_insert_with(|| {
            "cannot enumerate relationships; rebuild the index and retry".into()
        });
    }
    scan.finish(answer);
}

#[cfg(test)]
mod tests {
    use super::FILES;
    use rusqlite::Connection;

    #[test]
    fn relationship_lookahead_is_an_ordered_index_range() -> rusqlite::Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(&crate::index::schema::ddl(true))?;
        let plan: String = db.query_row(&format!("EXPLAIN QUERY PLAN {FILES}"), [2], |row| {
            row.get(3)
        })?;
        assert!(
            plan.contains("SEARCH files") && plan.contains("path>? AND path<?"),
            "{plan}"
        );
        let mut statement = db.prepare(FILES)?;
        for path in ["z.json", "a.json", "b.json"] {
            db.execute(
                "INSERT INTO files VALUES (?1, x'', 0, 'relationship', 'unreadable', NULL, NULL)",
                [format!("inventory/relationships/{path}")],
            )?;
        }
        let rows = statement
            .query_map([2], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(
            rows,
            [
                "inventory/relationships/a.json",
                "inventory/relationships/b.json"
            ]
        );
        Ok(())
    }
}
