//! Scan once, select details independently, then ask the kernel for the
//! reading of the whole examined prefix before the pager sees the answer.
use super::count;
use super::details::{Detail, LIMIT};
use crate::emit::{Answer, More, Row, shell_word};
use crate::error::Result;
use crate::index::query::Rec;
use crate::session::Session;
use crate::stale::effective;
use serde_json::json;
use writfold_core::guard::Fact;
use writfold_core::readings::{self, Evidence};
use writfold_core::verdict::Verdict;

#[derive(Default)]
struct Scan {
    seen: Vec<Option<Verdict>>,
    // With five selected, the first omission must be among the first six.
    leading: Vec<(u32, u32)>,
    cut: bool,
}

impl Scan {
    fn read(
        session: &Session<'_>,
        rec: &Rec,
        resolved: bool,
        room: &mut usize,
        mut select: impl FnMut(Detail),
    ) -> Self {
        let mut scan = Self::default();
        scan.cut = !resolved
            || effective::visit_prefix(&session.conn, &rec.path, room, |cite| {
                if scan.leading.len() <= LIMIT {
                    scan.leading.push((cite.ord, cite.line));
                }
                let detail = Detail::read(session, cite);
                scan.seen.push(detail.verdict);
                select(detail);
            })
            .unwrap_or(true)
            || (!scan.seen.is_empty() && !session.verdict_faults().is_empty());
        scan
    }

    fn attach(&self, rec: &Rec, selected: &[Detail], row: &mut Row, answer: &mut Answer) {
        let decision = selected.iter().filter(|d| d.cite.path == rec.path);
        let reading = readings::evidence(&self.seen, self.cut, decision.clone().count());
        answer.partial |= reading.partial;
        answer.flagged |= reading.current == Fact::Unmet;
        count(answer, "stale", reading.stale);
        count(answer, "evidence_unknown", reading.unknown);
        count(answer, "unchecked", reading.unchecked);
        count(answer, "evidence_omitted", reading.omitted);
        count(answer, "evidence_cut", usize::from(self.cut));
        row.more
            .push(summary(rec, reading, self.seen.len(), self.cut));
        if self.cut || reading.omitted > 0 {
            let line = self.leading.iter().find_map(|(ord, line)| {
                (!decision.clone().any(|d| d.cite.ord == *ord)).then_some(*line)
            });
            row.more.push(next(rec, line, self.cut));
        }
    }
}

fn summary(rec: &Rec, reading: Evidence, scanned: usize, cut: bool) -> More {
    let status = match reading.current {
        Fact::Met => "fresh",
        Fact::Unmet => "stale",
        Fact::Unknown if reading.empty => "none",
        Fact::Unknown => "unknown",
    };
    let mut text = format!("cached {status}");
    let mut extra = vec![("basis", json!("cached"))];
    for (name, value) in [
        ("scanned", scanned),
        ("fresh", reading.fresh),
        ("stale", reading.stale),
        ("unknown", reading.unknown),
        ("unchecked", reading.unchecked),
        ("omitted", reading.omitted),
    ] {
        text.push_str(&format!(" {name}={value}"));
        extra.push((name, json!(value)));
    }
    extra.push(("cut", json!(cut)));
    if cut {
        text.push_str(" cut=yes unscanned=unknown");
        extra.push(("unscanned", json!(null)));
    } else {
        text.push_str(" cut=no");
    }
    More {
        label: "evidence",
        status: Some(status.into()),
        text,
        path: Some(rec.path.clone()),
        line: Some(rec.line),
        extra,
        ..More::default()
    }
}

fn next(rec: &Rec, line: Option<u32>, cut: bool) -> More {
    let path = shell_word(&rec.path);
    let omitted = if line.is_some() {
        "first omitted; "
    } else {
        ""
    };
    let mut text = format!("{omitted}read {path} for all tokens; ");
    if cut {
        text.push_str(&format!(
            "for a work limit retry {} with larger WRITFOLD_KB_WORK; ",
            shell_word(&rec.id)
        ));
    }
    text.push_str(&format!(
        "for non-fresh rows (may run checkers and update cache; --cached avoids both): writfold kb stale {path}"
    ));
    More {
        label: "next",
        text,
        path: Some(rec.path.clone()),
        line,
        ..More::default()
    }
}

pub(in crate::verbs) fn why(
    session: &Session<'_>,
    rec: &Rec,
    resolved: bool,
    room: &mut usize,
    row: &mut Row,
    answer: &mut Answer,
) -> Result<()> {
    let mut selected = Vec::new();
    let scan = Scan::read(session, rec, resolved, room, |detail| {
        if selected.len() < LIMIT {
            selected.push(detail);
        }
    });
    // Keep the historical citation locators. Session::shown never opens a
    // verdict view at --at; those deliberate absences are not cache misses.
    if session.at.is_none() {
        scan.attach(rec, &selected, row, answer);
    } else if scan.cut {
        answer.partial = true;
        row.more.push(More {
            label: "next",
            text: "citation list incomplete; inspect this file at the requested commit".into(),
            path: Some(rec.path.clone()),
            ..More::default()
        });
    }
    for detail in selected {
        detail.why(session, row)?;
    }
    Ok(())
}

pub(in crate::verbs) fn context(
    session: &Session<'_>,
    rec: &Rec,
    resolved: bool,
    dossier: Option<&Rec>,
    row: &mut Row,
    answer: &mut Answer,
) -> Vec<Row> {
    let mut selected = Vec::new();
    let limit = crate::verbs::impact::work();
    let mut room = limit;
    let scan = Scan::read(session, rec, resolved, &mut room, |d| {
        d.select(&mut selected)
    });
    if let Some(file) = dossier.filter(|file| file.path != rec.path) {
        let mut room = limit;
        let mut unchecked = 0usize;
        let cut = effective::visit_prefix(&session.conn, &file.path, &mut room, |cite| {
            let detail = Detail::read(session, cite);
            if detail.verdict.is_none() {
                unchecked = unchecked.saturating_add(1);
            }
            detail.select(&mut selected);
        })
        .unwrap_or(true);
        if cut {
            answer.partial = true;
            answer
                .notes
                .push(format!("incomplete dossier citation scan: {}", file.path));
        }
        if unchecked > 0 {
            answer.notes.push(format!("{unchecked} citation(s) in the dossier have no cached verdict; run `writfold kb stale {}`", shell_word(&file.path)));
        }
        count(
            answer,
            "stale",
            selected.iter().filter(|d| d.cite.path == file.path).count(),
        );
    }
    scan.attach(rec, &selected, row, answer);
    selected.iter().map(Detail::context).collect()
}
