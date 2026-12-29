//! `kb policy` `would-owe` rows (#1846, RFC `docs/rfcs/2026-12-26-who-said-it.md`):
//!
//! For each gate waiver, checklist not-applicable cover, skipped plan step,
//! and accepted decision that would be owed once the strict authorship default
//! takes effect (#1847), lists one `would-owe` row naming the record and the
//! single configuration line that keeps it counting as it does today.
//! Nothing counts differently yet.
use crate::author::{Stamp, default_policy, keep_line};
use crate::emit::{More, Row};
use crate::gate::def::Definition;
use crate::gate::statement::{self, Kind};
use crate::index::query;
use crate::runs;
use crate::session::Session;
use std::collections::BTreeMap;
use writfold_core::author::{Act, Author, counts};
use writfold_core::checklist::Outcome;

/// Findings of [`scan`].
pub struct WouldOwe {
    pub rows: Vec<Row>,
    pub would_owe: usize,
    pub kept: usize,
}

fn keep_more(key: &str, stamp: &Stamp, path: &str) -> More {
    More {
        label: "keep",
        text: keep_line(key, stamp),
        path: Some(path.to_owned()),
        ..More::default()
    }
}

/// Append `would-owe` rows and trailer counts to `answer` (#1846).
pub fn append(
    answer: &mut crate::emit::Answer,
    session: &Session<'_>,
    defs: &[Definition],
    required_path: Option<&str>,
) {
    let would = scan(session, defs, required_path);
    answer.rows.extend(would.rows);
    if would.would_owe > 0 {
        answer.counts.push(("would_owe", would.would_owe));
    }
    if would.kept > 0 {
        answer.counts.push(("kept", would.kept));
    }
}

/// Scan open runs' waivers, not-applicable covers, and skips, plus accepted
/// decisions, against [`default_policy`].
pub fn scan(session: &Session<'_>, defs: &[Definition], required_path: Option<&str>) -> WouldOwe {
    let policy = default_policy();
    let def_path: BTreeMap<&str, &str> = defs
        .iter()
        .map(|d| (d.id.as_str(), d.path.as_str()))
        .collect();
    let mut rows = Vec::new();
    let mut kept = 0usize;

    if let Ok(all_runs) = runs::all(session) {
        for (rec, _) in all_runs {
            if runs::state(session, &rec) != "open" {
                continue;
            }
            let run_dir = runs::dir(&rec);
            scan_waivers(session, &run_dir, &rec.id, &def_path, &policy, &mut rows);
            scan_covers(session, &run_dir, &rec.id, &def_path, &policy, &mut rows);
            scan_skips(
                session,
                &run_dir,
                &rec.id,
                required_path.unwrap_or(".writfold/plans/required.toml"),
                &policy,
                &mut rows,
            );
        }
    }
    scan_decisions(session, &policy, &mut rows, &mut kept);
    let would_owe = rows.len();
    WouldOwe {
        rows,
        would_owe,
        kept,
    }
}

fn scan_waivers(
    session: &Session<'_>,
    run_dir: &str,
    run_id: &str,
    def_path: &BTreeMap<&str, &str>,
    policy: &writfold_core::author::Policy,
    rows: &mut Vec<Row>,
) {
    let filed = statement::filed(&session.ws.root, run_dir, run_id);
    // Track newest valid statement per obligation (by seq, name).
    let mut newest: BTreeMap<&str, (u64, &str, &statement::Statement)> = BTreeMap::new();
    for f in &filed {
        let Ok(stmt) = &f.parsed else {
            continue;
        };
        let replace = newest
            .get(stmt.obligation.as_str())
            .is_none_or(|(s, n, _)| (stmt.seq, f.name.as_str()) > (*s, *n));
        if replace {
            newest.insert(stmt.obligation.as_str(), (stmt.seq, f.name.as_str(), stmt));
        }
    }
    for (gate, (_, name, stmt)) in newest {
        if stmt.kind != Kind::Waived {
            continue;
        }
        let stamp = stmt.effective_author();
        if counts(policy, Act::Waive, stamp.witness) {
            continue;
        }
        let path = format!("{run_dir}/{}/{name}", statement::DIR);
        let fallback = format!(".writfold/gates/{gate}.toml");
        let cfg_path = def_path.get(gate).copied().unwrap_or(&fallback);
        rows.push(Row {
            kind: "would-owe",
            id: format!("gate:{gate}"),
            text: format!("met by a waiver {}", stamp.describe()),
            path: Some(path),
            line: Some(1),
            section: Some("policy"),
            more: vec![keep_more("waived_from", &stamp, cfg_path)],
            ..Row::default()
        });
    }
}

fn scan_covers(
    session: &Session<'_>,
    run_dir: &str,
    run_id: &str,
    def_path: &BTreeMap<&str, &str>,
    policy: &writfold_core::author::Policy,
    rows: &mut Vec<Row>,
) {
    let filed = crate::gate::checklist::filed(&session.ws.root, run_dir, run_id);
    let mut newest: BTreeMap<(&str, &str), (u64, &str, &crate::gate::checklist::cover::Cover)> =
        BTreeMap::new();
    for f in &filed {
        let Ok(cov) = &f.parsed else {
            continue;
        };
        let key = (cov.gate.as_str(), cov.item.as_str());
        let replace = newest
            .get(&key)
            .is_none_or(|(s, n, _)| (cov.seq, f.name.as_str()) > (*s, *n));
        if replace {
            newest.insert(key, (cov.seq, f.name.as_str(), cov));
        }
    }
    for ((gate, item), (_, name, cov)) in newest {
        if cov.outcome != Outcome::NotApplicable {
            continue;
        }
        let stamp = cov.effective_author();
        if counts(policy, Act::CoverNotApplicable, stamp.witness) {
            continue;
        }
        let path = format!("{run_dir}/{}/{name}", crate::gate::checklist::cover::DIR);
        let fallback = format!(".writfold/gates/{gate}.toml");
        let cfg_path = def_path.get(gate).copied().unwrap_or(&fallback);
        rows.push(Row {
            kind: "would-owe",
            id: format!("gate:{gate}.{item}"),
            text: format!("set aside as not-applicable ({})", stamp.describe()),
            path: Some(path),
            line: Some(1),
            section: Some("policy"),
            more: vec![keep_more("waived_from", &stamp, cfg_path)],
            ..Row::default()
        });
    }
}

fn scan_skips(
    session: &Session<'_>,
    run_dir: &str,
    run_id: &str,
    required_path: &str,
    policy: &writfold_core::author::Policy,
    rows: &mut Vec<Row>,
) {
    let graph = crate::plan::fold::read(&session.ws.root, run_dir, run_id);
    for step in &graph.steps {
        if step.done.is_some() {
            continue;
        }
        let Some((path, skip)) = &step.skipped else {
            continue;
        };
        let stamp = skip.author.clone().unwrap_or_else(Stamp::unwitnessed);
        if counts(policy, Act::Skip, stamp.witness) {
            continue;
        }
        rows.push(Row {
            kind: "would-owe",
            id: format!("step:{}", skip.node),
            text: format!("closed by a skip {}", stamp.describe()),
            path: Some(path.clone()),
            line: Some(1),
            section: Some("policy"),
            more: vec![keep_more("skipped_from", &stamp, required_path)],
            ..Row::default()
        });
    }
}

fn scan_decisions(
    session: &Session<'_>,
    policy: &writfold_core::author::Policy,
    rows: &mut Vec<Row>,
    kept: &mut usize,
) {
    let Ok(decisions) = query::records(
        &session.conn,
        "kind = 'decision' AND status = 'accepted' ORDER BY id",
        &[],
    ) else {
        return;
    };
    for rec in decisions {
        let text = session.text(&rec.path).unwrap_or_default();
        let stamp = Stamp::read_frontmatter_field(&text, "accepted_author");
        if counts(policy, Act::Accept, stamp.witness) {
            continue;
        }
        let desc = if stamp.author() == Author::Unwitnessed {
            *kept += 1;
            "accepted before authorship was recorded (nobody vouches for it)"
        } else {
            "accepted by a model"
        };
        rows.push(Row {
            kind: "would-owe",
            id: format!("decision:{}", rec.id),
            text: desc.to_owned(),
            path: Some(rec.path),
            line: Some(1),
            section: Some("policy"),
            more: vec![keep_more("accepted_from", &stamp, ".writfold/policy.toml")],
            ..Row::default()
        });
    }
}
