//! Tree indexing and batched committed blob reads for `snapshots check` (#1621).
use super::{clean_rel, is_regular_mode};
use crate::error::{KbError, Result};
use crate::stale::kinds::{Freshness as KindFreshness, Kinds};
use crate::workspace::{CANCELLED, budgets};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use writfold_core::crawl;
use writfold_core::verdict::Lifetime;
use writfold_domain::GitObjectId;
use writfold_runtime::git::{GateEntry, GitExecutable, pinned_blobs};
use writfold_sources::instant::{self, Ttl};
use writfold_sources::snapshot::{RecordFile, Report, parse_record_name};

pub(super) type Siblings<'a> = HashMap<&'a str, Vec<(&'a str, RecordFile<'a>, &'a GateEntry)>>;

pub(super) fn split_dir_base(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

pub(super) fn join_prefix(prefix: &str, rel: &str) -> String {
    if prefix.is_empty() {
        rel.to_owned()
    } else {
        format!("{prefix}/{rel}")
    }
}

pub(super) fn kind_lifetime(kinds: &Kinds, source: &str) -> Lifetime<i64> {
    let Some(decl) = kinds.get(source) else {
        return Lifetime::Never;
    };
    if decl.freshness == KindFreshness::Immutable {
        return Lifetime::Immutable;
    }
    match instant::ttl(decl.default_ttl.as_deref()) {
        Some(Ttl::Seconds(s)) => Lifetime::Default(s),
        _ => Lifetime::Never,
    }
}

pub(super) fn index_tree<'a>(
    entries: &'a [GateEntry],
) -> (HashMap<&'a str, &'a GateEntry>, Siblings<'a>) {
    let mut by_path = HashMap::with_capacity(entries.len());
    let mut by_dir: Siblings<'a> = HashMap::new();
    for e in entries {
        by_path.insert(e.path.as_str(), e);
        if !is_regular_mode(e.mode) {
            continue;
        }
        let (dir, base) = split_dir_base(&e.path);
        if let Some(parsed) = parse_record_name(base) {
            by_dir.entry(dir).or_default().push((base, parsed, e));
        }
    }
    (by_path, by_dir)
}

pub(super) fn fetch_blobs<'a>(
    git: &GitExecutable<'_>,
    git_dir: &Path,
    commit: &GitObjectId,
    in_prefix: &str,
    by_path: &HashMap<&'a str, &'a GateEntry>,
    by_dir: &Siblings<'a>,
    report: &Report,
) -> Result<HashMap<String, Vec<u8>>> {
    let mut needed: BTreeSet<&str> = BTreeSet::new();
    for o in &report.outcomes {
        let Some(outcome) = o.outcome_kind() else {
            continue;
        };
        if !crawl::copies(&outcome) {
            continue;
        }
        let Some(rel) = o
            .file
            .as_deref()
            .and_then(|r| clean_rel(r).ok())
            .filter(|r| !r.is_empty())
        else {
            continue;
        };
        let full = join_prefix(in_prefix, &rel);
        let Some(entry) = by_path
            .get(full.as_str())
            .filter(|e| is_regular_mode(e.mode))
        else {
            continue;
        };
        needed.insert(entry.id.as_str());
        let (dir, base) = split_dir_base(&full);
        if let Some(siblings) = by_dir.get(dir) {
            for (_, parsed, rec_entry) in siblings {
                if parsed.file() == base {
                    needed.insert(rec_entry.id.as_str());
                }
            }
        }
    }
    if needed.is_empty() {
        return Ok(HashMap::new());
    }
    let mut ids = Vec::with_capacity(needed.len());
    for oid in &needed {
        ids.push(
            GitObjectId::new(commit.format(), (*oid).to_owned())
                .map_err(|e| KbError::Refused(format!("bad blob ID {oid}: {e}")))?,
        );
    }
    let bodies = pinned_blobs(git, git_dir, &ids, budgets()?, &CANCELLED)?;
    let mut map = HashMap::with_capacity(ids.len());
    for (id, body) in ids.into_iter().zip(bodies) {
        map.insert(id.as_str().to_owned(), body);
    }
    Ok(map)
}
