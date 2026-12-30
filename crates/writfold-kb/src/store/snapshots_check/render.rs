//! Render `writfold kb snapshots check` rows, trailer and `check.json` (#1621).
use super::verify::{CheckedRow, Judged};
use crate::emit::{Answer, More, Row};
use serde_json::json;
use writfold_core::crawl::{self, Outcome};
use writfold_sources::citations::seen;
use writfold_sources::instant;
use writfold_sources::snapshot::{
    CheckCounts, CheckMeta, CheckReport, OutcomeRow, OwedList, Report, verdict_word,
};

pub(super) struct Meta<'a> {
    pub store: &'a str,
    pub commit: &'a str,
    pub report_path: &'a str,
    pub report_sha256: &'a str,
    pub owed_sha256: &'a str,
    pub now: i64,
    pub title_note: Option<String>,
}

fn format_item(o: &OutcomeRow, checked: &CheckedRow) -> Row {
    let mut flags = Vec::new();
    let mut more = Vec::new();
    let text = if !checked.sound {
        flags.push("unsound".to_owned());
        format!(
            "unsound: {}",
            checked.why.as_deref().unwrap_or("not borne out by store")
        )
    } else if crawl::copies(&checked.item.outcome) {
        let cite = checked.cite.as_deref().unwrap_or("");
        if checked.item.fresh {
            match checked.fresh_until {
                Some(until) => format!("sound, fresh until {} {cite}", seen(until)),
                None => format!("sound, fresh {cite}"),
            }
        } else {
            flags.push("stale".to_owned());
            format!("sound, expired {cite}")
        }
    } else if checked.item.outcome == Outcome::Withheld {
        let suffix = o
            .reason
            .as_deref()
            .map(|r| format!(": {r}"))
            .unwrap_or_default();
        if checked.counts {
            format!("withheld (allowed){suffix}")
        } else {
            format!("not allowed here{suffix}")
        }
    } else if checked.item.outcome == Outcome::Gone {
        more.push(More {
            label: "next",
            text: "drop it from the list, or change what cites it".to_owned(),
            ..More::default()
        });
        o.reason
            .clone()
            .unwrap_or_else(|| "source said not there".to_owned())
    } else {
        o.reason.clone().unwrap_or_default()
    };

    let mut extra = vec![
        ("source", json!(o.source)),
        ("locator", json!(o.locator)),
        ("sound", json!(checked.sound)),
        ("counts", json!(checked.counts)),
    ];
    if let Some(cite) = &checked.cite {
        extra.push(("cite", json!(cite)));
    }
    if let Some(file) = &o.file {
        extra.push(("file", json!(file)));
    }
    if let Some(sha) = &o.sha256 {
        extra.push(("sha256", json!(sha)));
    }
    if let Some(s) = &o.seen {
        extra.push(("seen", json!(s)));
    }
    if let Some(reason) = &o.reason {
        extra.push(("reason", json!(reason)));
    }
    Row {
        kind: "item",
        id: format!("{}:{}", o.source, o.locator),
        status: Some(o.outcome.clone()),
        text: text.trim().to_owned(),
        flags,
        more,
        section: Some("items"),
        extra,
        ..Row::default()
    }
}

fn collect_rows(owed: &OwedList, report: &Report, judged: &Judged) -> Vec<Row> {
    let mut rows = Vec::with_capacity(
        judged.rows.len() + judged.missing_owed.len() + report.left.len() + report.findings.len(),
    );
    for (o, checked) in report.outcomes.iter().zip(&judged.rows) {
        rows.push(format_item(o, checked));
    }
    for &idx in &judged.missing_owed {
        if let Some(k) = owed.keys.get(idx) {
            rows.push(Row {
                kind: "owed",
                id: format!("{}:{}", k.source, k.locator),
                status: Some("missing".to_owned()),
                text: "has no row".to_owned(),
                section: Some("owed"),
                extra: vec![("source", json!(k.source)), ("locator", json!(k.locator))],
                ..Row::default()
            });
        }
    }
    for l in &report.left {
        rows.push(Row {
            kind: "left",
            id: format!("{}:{}", l.source, l.locator),
            text: l
                .reason
                .as_deref()
                .map(|r| format!("({r})"))
                .unwrap_or_default(),
            section: Some("left"),
            extra: vec![
                ("source", json!(l.source)),
                ("locator", json!(l.locator)),
                ("reason", json!(l.reason)),
            ],
            ..Row::default()
        });
    }
    for f in &report.findings {
        rows.push(Row {
            kind: "finding",
            id: format!("{}:{}:{}", f.check, f.source, f.locator),
            text: f.text.clone(),
            flags: if f.blocking {
                vec!["blocking".to_owned()]
            } else {
                Vec::new()
            },
            section: Some("findings"),
            extra: vec![
                ("check", json!(f.check)),
                ("source", json!(f.source)),
                ("locator", json!(f.locator)),
                ("blocking", json!(f.blocking)),
            ],
            ..Row::default()
        });
    }
    rows
}

pub(super) fn build(
    meta: Meta<'_>,
    owed: &OwedList,
    report: &Report,
    judged: &Judged,
) -> (Answer, CheckReport) {
    let rows = collect_rows(owed, report, judged);
    let handin = verdict_word(judged.derived).to_owned();
    let short_rev = meta.commit.get(..12).unwrap_or(meta.commit);
    let mut notes = Vec::new();
    if let Some(note) = meta.title_note {
        notes.push(note);
    }
    if owed.keys.is_empty() {
        notes.push("the owed list is empty; an empty list never passes".to_owned());
    }
    let answer = Answer {
        rows,
        notes,
        words: vec![
            ("handin", handin.clone()),
            ("claimed", report.claimed.clone()),
            ("stop", report.stop.clone()),
            ("store", format!("{}@{short_rev}", meta.store)),
        ],
        counts: vec![
            ("owed", owed.keys.len()),
            ("answered", judged.answered as usize),
            ("left", report.left.len()),
            ("findings", report.findings.len()),
            ("blocking", judged.blocking as usize),
            ("withheld", judged.withheld as usize),
            ("unsound", judged.unsound as usize),
            ("gone", judged.gone as usize),
        ],
        ..Answer::default()
    };
    let check_report = CheckReport::new(
        CheckMeta {
            store: meta.store.to_owned(),
            rev: meta.commit.to_owned(),
            report: meta.report_path.to_owned(),
            report_sha256: meta.report_sha256.to_owned(),
            owed_sha256: meta.owed_sha256.to_owned(),
            checked_at: instant::stamp(meta.now),
            handin,
            claimed: report.claimed.clone(),
            stop: report.stop.clone(),
        },
        CheckCounts {
            owed: owed.keys.len() as u64,
            answered: judged.answered,
            left: report.left.len() as u64,
            findings: report.findings.len() as u64,
            blocking: judged.blocking,
            withheld: judged.withheld,
            unsound: judged.unsound,
            gone: judged.gone,
        },
    );
    (answer, check_report)
}
