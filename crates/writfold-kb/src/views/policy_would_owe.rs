//! `kb policy` `would-owe` and authorship `left-open` rows (#1846, #1847,
//! RFC `docs/rfcs/2026-12-26-who-said-it.md`).
//!
//! Reads the actual configured policies (`waived_from`, `skipped_from`,
//! `accepted_from`, and `.writfold/kept-acceptances.json`), so once a project
//! answers an item or creates the keeping, no unanswered `would-owe` row
//! remains; places opened beyond the operator alone (and the keeping file
//! itself) are shown as `left-open` rows.
use crate::author::{
    Stamp, default_policy, keep_line,
    keeping::{self, Acceptance},
    policy::{kb_policy, opens_beyond_operator},
};
use crate::emit::{More, Row};
use crate::gate::def::Definition;
use crate::gate::statement::{self, Kind};
use crate::index::query;
use crate::runs;
use crate::session::Session;
use std::collections::BTreeMap;
use writfold_core::author::{Act, Author, Policy, counts};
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

/// Append `would-owe` and authorship `left-open` rows plus trailer counts (#1846, #1847).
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
/// decisions, against each place's configured policy and keeping record.
pub fn scan(session: &Session<'_>, defs: &[Definition], required_path: Option<&str>) -> WouldOwe {
    let def_map: BTreeMap<&str, &Definition> = defs.iter().map(|d| (d.id.as_str(), d)).collect();
    let default = default_policy();
    let req = crate::plan::required::find(&session.ws.root, None).unwrap_or_default();
    let skip_policy = req.author_policy();
    let mut rows = Vec::new();
    let mut kept = 0usize;

    if let Ok(all_runs) = runs::all(session) {
        for (rec, _) in all_runs {
            if runs::state(session, &rec) != "open" {
                continue;
            }
            let run_dir = runs::dir(&rec);
            scan_waivers(session, &run_dir, &rec.id, &def_map, &default, &mut rows);
            scan_covers(session, &run_dir, &rec.id, &def_map, &default, &mut rows);
            scan_skips(
                session,
                &run_dir,
                &rec.id,
                required_path.unwrap_or(".writfold/plans/required.toml"),
                &skip_policy,
                &mut rows,
            );
        }
    }
    scan_decisions(session, &mut rows, &mut kept);
    let would_owe = rows.len();
    scan_left_open(session, defs, &req, required_path, &mut rows);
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
    defs: &BTreeMap<&str, &Definition>,
    default: &Policy,
    rows: &mut Vec<Row>,
) {
    let filed = statement::filed(&session.ws.root, run_dir, run_id);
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
        let policy = defs
            .get(gate)
            .map(|d| d.author_policy())
            .unwrap_or(*default);
        let stamp = stmt.effective_author();
        if counts(&policy, Act::Waive, stamp.witness) {
            continue;
        }
        let path = format!("{run_dir}/{}/{name}", statement::DIR);
        let fallback = format!(".writfold/gates/{gate}.toml");
        let cfg_path = defs
            .get(gate)
            .map_or(fallback.as_str(), |d| d.path.as_str());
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
    defs: &BTreeMap<&str, &Definition>,
    default: &Policy,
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
        let policy = defs
            .get(gate)
            .map(|d| d.author_policy())
            .unwrap_or(*default);
        let stamp = cov.effective_author();
        if counts(&policy, Act::CoverNotApplicable, stamp.witness) {
            continue;
        }
        let path = format!("{run_dir}/{}/{name}", crate::gate::checklist::cover::DIR);
        let fallback = format!(".writfold/gates/{gate}.toml");
        let cfg_path = defs
            .get(gate)
            .map_or(fallback.as_str(), |d| d.path.as_str());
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
    policy: &Policy,
    rows: &mut Vec<Row>,
) {
    let graph = crate::plan::fold::read(&session.ws.root, run_dir, run_id);
    for step in &graph.steps {
        if step.done.is_some() {
            continue;
        }
        let Some((path, skip)) = step.untaken_skip.as_ref().or(step.skipped.as_ref()) else {
            continue;
        };
        let stamp = skip.effective_author();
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

fn scan_decisions(session: &Session<'_>, rows: &mut Vec<Row>, kept: &mut usize) {
    let policy = kb_policy(&session.ws.root);
    let keeping = keeping::read(&session.ws.root);
    let kept_entries = keeping
        .as_ref()
        .map(keeping::Keeping::kernel_entries)
        .unwrap_or_default();
    let Ok(decisions) = query::records(
        &session.conn,
        "kind = 'decision' AND status = 'accepted' ORDER BY id",
        &[],
    ) else {
        return;
    };
    for rec in decisions {
        let text = session.text(&rec.path).unwrap_or_default();
        match keeping::judge_bytes(
            &policy,
            &kept_entries,
            &rec.id,
            rec.status.as_deref(),
            text.as_bytes(),
        ) {
            Acceptance::Counted | Acceptance::Other => {}
            Acceptance::Kept => *kept += 1,
            Acceptance::Unwitnessed => {
                let stamp = Stamp::read_frontmatter_field(&text, "accepted_author");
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
                    more: vec![keep_more("accepted_from", &stamp, ".writfold/kb.toml")],
                    ..Row::default()
                });
            }
        }
    }
}

fn scan_left_open(
    session: &Session<'_>,
    defs: &[Definition],
    req: &crate::plan::required::Required,
    required_path: Option<&str>,
    rows: &mut Vec<Row>,
) {
    for d in defs {
        if let Some(w) = d
            .waived_from
            .as_deref()
            .filter(|w| opens_beyond_operator(w))
        {
            rows.push(Row {
                kind: "left-open",
                id: format!("waived_from:{}", d.id),
                text: format!(
                    "waived_from = [{}] lets non-operator waivers count",
                    w.join(", ")
                ),
                path: Some(d.path.clone()),
                section: Some("policy"),
                ..Row::default()
            });
        }
    }
    if let Some(w) = req
        .skipped_from
        .as_deref()
        .filter(|w| opens_beyond_operator(w))
    {
        rows.push(Row {
            kind: "left-open",
            id: "skipped_from".into(),
            text: format!(
                "skipped_from = [{}] lets non-operator skips count",
                w.join(", ")
            ),
            path: Some(
                required_path
                    .unwrap_or(".writfold/plans/required.toml")
                    .into(),
            ),
            section: Some("policy"),
            ..Row::default()
        });
    }
    if let Some(cfg) = crate::write::commit::config_at(&session.ws.root)
        && let Some(w) = cfg
            .accepted_from
            .as_deref()
            .filter(|w| opens_beyond_operator(w))
    {
        rows.push(Row {
            kind: "left-open",
            id: "accepted_from".into(),
            text: format!(
                "accepted_from = [{}] lets non-operator acceptances count",
                w.join(", ")
            ),
            path: Some(crate::write::commit::SETTING.into()),
            section: Some("policy"),
            ..Row::default()
        });
    }
    if let Some(k) = keeping::read(&session.ws.root) {
        rows.push(Row {
            kind: "left-open",
            id: "kept-acceptances".into(),
            text: format!(
                "kept {} accepted decision(s) from before authorship was recorded ({})",
                k.entries.len(),
                k.digest
            ),
            path: Some(keeping::PATH.into()),
            section: Some("policy"),
            ..Row::default()
        });
    }
}
