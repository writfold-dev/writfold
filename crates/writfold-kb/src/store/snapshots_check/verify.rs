//! Batched committed-store verification and kernel judgment for
//! `writfold kb snapshots check` (#1621).
use super::blobs::{Siblings, fetch_blobs, index_tree, join_prefix, kind_lifetime, split_dir_base};
use super::{clean_rel, is_regular_mode};
use crate::error::Result;
use crate::stale::kinds::Kinds;
use std::collections::HashMap;
use std::path::Path;
use writfold_core::crawl::{self, Gate, Item, Outcome, ReportFacts, Stop, Verdict};
use writfold_core::verdict::Lifetime;
use writfold_domain::GitObjectId;
use writfold_runtime::git::{GateEntry, GitExecutable};
use writfold_sources::citations::{seen_of, source_token};
use writfold_sources::instant;
use writfold_sources::snapshot::{
    OutcomeRow, OwedList, RecordFile, Report, Snapshot, is_sha256_hex, locator_bare, sha256_hex,
};

pub(super) struct Context<'a> {
    pub git: &'a GitExecutable<'a>,
    pub git_dir: &'a Path,
    pub commit: &'a GitObjectId,
    pub entries: &'a [GateEntry],
    pub kinds: &'a Kinds,
    pub in_prefix: &'a str,
    pub allow_withheld: bool,
    pub now: i64,
    pub titled: bool,
}

pub(super) struct CheckedRow {
    pub item: Item,
    pub sound: bool,
    pub counts: bool,
    pub cite: Option<String>,
    pub fresh_until: Option<i64>,
    pub why: Option<String>,
}

pub(super) struct Judged {
    pub rows: Vec<CheckedRow>,
    pub missing_owed: Vec<usize>,
    pub derived: Verdict,
    pub gate: Gate,
    pub answered: u64,
    pub blocking: u64,
    pub withheld: u64,
    pub unsound: u64,
    pub gone: u64,
}

struct CopyCheck {
    named: bool,
    bytes: bool,
    dated: bool,
    fresh: bool,
    bare: bool,
    cite: Option<String>,
    fresh_until: Option<i64>,
    why: Option<String>,
}

fn bad_copy(bare: bool, why: Option<String>, fallback: String) -> CopyCheck {
    CopyCheck {
        named: false,
        bytes: false,
        dated: false,
        fresh: false,
        bare,
        cite: None,
        fresh_until: None,
        why: why.or(Some(fallback)),
    }
}

fn check_siblings<'a>(
    siblings: Option<&Vec<(&'a str, RecordFile<'a>, &'a GateEntry)>>,
    blobs: &HashMap<String, Vec<u8>>,
    base: &str,
    o: &OutcomeRow,
    row_sha: Option<&str>,
    bare: &mut bool,
    why: &mut Option<String>,
) -> (bool, Vec<i64>) {
    let mut named = false;
    let mut valid_takens = Vec::new();
    let Some(siblings) = siblings else {
        return (false, valid_takens);
    };
    for (_, parsed, rec_entry) in siblings {
        if parsed.file() != base {
            continue;
        }
        let Some(rec_bytes) = blobs.get(&rec_entry.id) else {
            continue;
        };
        let rec = match Snapshot::parse_strict(rec_bytes) {
            Ok(rec) => rec,
            Err(e) => {
                *bare = false;
                if why.is_none() {
                    *why = Some(e.to_string());
                }
                continue;
            }
        };
        if !locator_bare(&rec.source, &rec.locator) {
            *bare = false;
            if why.is_none() {
                *why = Some("record locator holds forbidden form or credentials".into());
            }
            continue;
        }
        let matches_row = rec.file == base
            && rec.source == o.source
            && rec.locator == o.locator
            && row_sha == Some(rec.sha256.as_str());
        let Some(rec_taken) = matches_row.then(|| instant::parse(&rec.taken)).flatten() else {
            continue;
        };
        if let RecordFile::Confirmation {
            taken: name_taken, ..
        } = parsed
            && rec_taken != *name_taken
        {
            continue;
        }
        named = true;
        valid_takens.push(rec_taken);
    }
    (named, valid_takens)
}

fn check_copy<'a>(
    ctx: &Context<'a>,
    by_path: &HashMap<&'a str, &'a GateEntry>,
    by_dir: &Siblings<'a>,
    blobs: &HashMap<String, Vec<u8>>,
    o: &OutcomeRow,
    outcome: Outcome,
    bounds: (i64, i64),
) -> CopyCheck {
    let mut bare = locator_bare(&o.source, &o.locator);
    let mut why = (!bare).then(|| "locator holds forbidden form or credentials".into());
    let Some(raw_rel) = o.file.as_deref() else {
        return bad_copy(bare, why, "missing `file`".into());
    };
    let Some(rel) = clean_rel(raw_rel).ok().filter(|r| !r.is_empty()) else {
        return bad_copy(bare, why, "invalid relative path".into());
    };
    let full = join_prefix(ctx.in_prefix, &rel);
    let Some(file_entry) = by_path.get(full.as_str()) else {
        return bad_copy(
            bare,
            why,
            format!("{full} is not committed at this revision"),
        );
    };
    if !is_regular_mode(file_entry.mode) {
        return bad_copy(bare, why, format!("{full} is not a regular file"));
    }
    let row_sha = o.sha256.as_deref().filter(|s| is_sha256_hex(s));
    let bytes = row_sha
        .and_then(|want| blobs.get(&file_entry.id).map(|b| sha256_hex(b) == want))
        .unwrap_or(false);
    if !bytes && why.is_none() {
        why = Some("committed bytes do not match row sha256".into());
    }
    let (dir, base) = split_dir_base(&full);
    let (named, valid_takens) = check_siblings(
        by_dir.get(dir),
        blobs,
        base,
        o,
        row_sha,
        &mut bare,
        &mut why,
    );
    if !named && why.is_none() {
        why = Some("no matching committed snapshot record beside the copy".into());
    }
    let row_seen = o.seen.as_deref().and_then(instant::parse);
    let in_run = |t: i64| match outcome {
        Outcome::Kept | Outcome::Confirmed => t >= bounds.0 && t <= bounds.1,
        _ => true,
    };
    let dated = row_seen.is_some_and(|t| t <= ctx.now && in_run(t) && valid_takens.contains(&t));
    if !dated && why.is_none() {
        why = Some(
            "row `seen` is missing, after the clock, outside the run, or matches no record".into(),
        );
    }
    let life = kind_lifetime(ctx.kinds, &o.source);
    let fresh = row_seen.is_some_and(|t| crawl::unexpired(t, life, ctx.now));
    let fresh_until = match (row_seen, life) {
        (Some(t), Lifetime::Default(ttl) | Lifetime::Token(ttl)) => t.checked_add(ttl),
        _ => None,
    };
    let cite = o
        .seen
        .as_deref()
        .and_then(seen_of)
        .and_then(|s| source_token(&o.source, &o.locator, &s, None).ok());
    CopyCheck {
        named,
        bytes,
        dated,
        fresh,
        bare,
        cite,
        fresh_until,
        why,
    }
}

struct Tally {
    items: Vec<Item>,
    rows: Vec<CheckedRow>,
    present_keys: HashMap<u64, bool>,
    withheld: u64,
    unsound: u64,
    gone: u64,
}

fn evaluate_rows<'a>(
    ctx: &Context<'a>,
    by_path: &HashMap<&'a str, &'a GateEntry>,
    by_dir: &Siblings<'a>,
    blobs: &HashMap<String, Vec<u8>>,
    report: &'a Report,
    key_ids: &mut HashMap<(&'a str, &'a str), u64>,
) -> Tally {
    let bounds = (
        instant::parse(&report.started).unwrap_or(0),
        instant::parse(&report.ended).unwrap_or(0),
    );
    let mut tally = Tally {
        items: Vec::with_capacity(report.outcomes.len()),
        rows: Vec::with_capacity(report.outcomes.len()),
        present_keys: HashMap::new(),
        withheld: 0,
        unsound: 0,
        gone: 0,
    };
    for o in &report.outcomes {
        let outcome = o.outcome_kind().unwrap_or(Outcome::Error);
        let next = key_ids.len() as u64;
        let key_id = *key_ids
            .entry((o.source.as_str(), o.locator.as_str()))
            .or_insert(next);
        let checked = if crawl::copies(&outcome) {
            check_copy(ctx, by_path, by_dir, blobs, o, outcome, bounds)
        } else {
            let bare = locator_bare(&o.source, &o.locator);
            bad_copy(
                bare,
                (!bare).then(|| "locator holds forbidden form or credentials".into()),
                String::new(),
            )
        };
        let item = Item {
            key: key_id,
            outcome,
            named: checked.named,
            bytes: checked.bytes,
            dated: checked.dated,
            fresh: checked.fresh,
            bare: checked.bare,
        };
        let is_sound = crawl::sound(&item);
        let does_count = crawl::counts(ctx.allow_withheld, &item);
        if !is_sound {
            tally.unsound = tally.unsound.saturating_add(1);
        }
        if outcome == Outcome::Withheld {
            tally.withheld = tally.withheld.saturating_add(1);
        }
        if outcome == Outcome::Gone {
            tally.gone = tally.gone.saturating_add(1);
        }
        tally
            .present_keys
            .entry(key_id)
            .and_modify(|ok| *ok = *ok && is_sound && does_count)
            .or_insert(is_sound && does_count);
        tally.items.push(item);
        tally.rows.push(CheckedRow {
            item,
            sound: is_sound,
            counts: does_count,
            cite: checked.cite,
            fresh_until: checked.fresh_until,
            why: checked.why.filter(|w| !w.is_empty()),
        });
    }
    tally
}

pub(super) fn judge(ctx: Context<'_>, owed: &OwedList, report: &Report) -> Result<Judged> {
    let (by_path, by_dir) = index_tree(ctx.entries);
    let blobs = fetch_blobs(
        ctx.git,
        ctx.git_dir,
        ctx.commit,
        ctx.in_prefix,
        &by_path,
        &by_dir,
        report,
    )?;
    let mut key_ids: HashMap<(&str, &str), u64> = HashMap::new();
    let mut owed_ids: Vec<u64> = Vec::with_capacity(owed.keys.len());
    for k in &owed.keys {
        let next = key_ids.len() as u64;
        let id = *key_ids
            .entry((k.source.as_str(), k.locator.as_str()))
            .or_insert(next);
        owed_ids.push(id);
    }
    let tally = evaluate_rows(&ctx, &by_path, &by_dir, &blobs, report, &mut key_ids);
    let mut missing_owed = Vec::new();
    let mut answered = 0u64;
    for (idx, id) in owed_ids.iter().enumerate() {
        match tally.present_keys.get(id) {
            Some(true) => answered = answered.saturating_add(1),
            Some(false) => {}
            None => missing_owed.push(idx),
        }
    }
    let blocking = report.findings.iter().filter(|f| f.blocking).count() as u64;
    let facts = ReportFacts {
        may: ctx.allow_withheld,
        left: report.left.len() as u64,
        stop: report.stop_kind().unwrap_or(Stop::Cut),
        blocking,
        claimed: report.claimed_kind().unwrap_or(Verdict::Error),
        titled: ctx.titled,
    };
    let derived = crawl::derive(&owed_ids, &tally.items, &facts);
    let gate = crawl::gate(&owed_ids, &tally.items, &facts);
    Ok(Judged {
        rows: tally.rows,
        missing_owed,
        derived,
        gate,
        answered,
        blocking,
        withheld: tally.withheld,
        unsound: tally.unsound,
        gone: tally.gone,
    })
}
