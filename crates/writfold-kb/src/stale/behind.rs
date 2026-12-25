//! What a chosen target can support (#179): each verdict that says a
//! citation changed, moved or went is settled by the proved
//! [`writfold_core::referent::settle`] against how the cited commit relates
//! to the target. One walk (`rev-list` from the cited commits without the
//! target) answers for all of them; if it fails, each is asked on its own.
//!
//! Tested, not proved: the ancestry walk and the verdict-word mapping.
use super::ahead::Ahead;
use super::target::Resolved;
use super::{Checked, Cite, Verdict, rename};
use crate::error::Result;
use crate::workspace::{CANCELLED, budgets};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use writfold_core::referent::{Relation, settle};
use writfold_core::verdict::Verdict as Kernel;
use writfold_domain::GitObjectId;
use writfold_runtime::git::start::Programs;
use writfold_runtime::git::{GitExecutable, KbRepository, kb_beyond, kb_is_ancestor};

/// The kernel's word for a verdict.
pub fn word(v: &Verdict) -> Kernel {
    match v {
        Verdict::Fresh => Kernel::Fresh,
        Verdict::Moved { path: Some(_), .. } => Kernel::Renamed,
        Verdict::Moved { path: None, .. } => Kernel::Moved,
        Verdict::Changed { .. } => Kernel::Changed,
        Verdict::Gone { .. } => Kernel::Gone,
        Verdict::Expired => Kernel::Expired,
        Verdict::Renamed { .. } => Kernel::Renamed,
        Verdict::Unverifiable(_) => Kernel::Unverifiable,
        Verdict::Marked(_) => Kernel::Marked,
        Verdict::Due => Kernel::Due,
    }
}

/// How `cited` relates to the target, asked with up to two processes.
fn relation(
    git: &GitExecutable<'_>,
    git_dir: &Path,
    target: &GitObjectId,
    cited: &GitObjectId,
) -> Result<Relation> {
    if cited == target {
        return Ok(Relation::Contains);
    }
    let reads = KbRepository {
        git_dir,
        work_tree: None,
        programs: Programs::Off,
    };
    let (b, c) = (budgets()?, &CANCELLED);
    if kb_is_ancestor(git, reads, cited, target, b, c)? {
        return Ok(Relation::Contains);
    }
    if kb_is_ancestor(git, reads, target, cited, b, c)? {
        return Ok(Relation::Behind);
    }
    Ok(Relation::Diverged)
}

/// How each of `revs` relates to the target, in their order.
fn relations(
    (git, ahead): (&GitExecutable<'_>, &Ahead),
    git_dir: &Path,
    target: &GitObjectId,
    revs: &[&str],
) -> Result<Vec<Relation>> {
    let mut cited = Vec::new();
    for rev in revs {
        cited.push(ahead.commit(git, git_dir, rev)?);
    }
    let mut others: Vec<GitObjectId> = cited.iter().flatten().cloned().collect();
    others.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    others.dedup();
    others.retain(|id| id != target);
    let reads = KbRepository {
        git_dir,
        work_tree: None,
        programs: Programs::Off,
    };
    let walked = match ahead.together && !others.is_empty() {
        true => kb_beyond(git, reads, &others, target, budgets()?, &CANCELLED).ok(),
        false => None,
    };
    let walked = walked.as_deref().map(|listed| beyond(listed, target));
    cited
        .into_iter()
        .map(|id| match (id, &walked) {
            (None, _) => Ok(Relation::Unknown),
            (Some(id), Some((listed, behind))) => Ok(match listed.contains(id.as_str()) {
                _ if behind.contains(id.as_str()) => Relation::Behind,
                true => Relation::Diverged,
                false => Relation::Contains,
            }),
            (Some(id), None) => relation(git, git_dir, target, &id),
        })
        .collect()
}

/// The listed commits, and those of them that have the target among their
/// ancestors: the ones a walk from the target's children reaches. A commit is
/// listed only when the target lacks it (or, with a skewed clock, when Git
/// stopped looking early), and then no path leads from it to the target.
fn beyond<'a>(
    listed: &'a [(String, Vec<String>)],
    target: &'a GitObjectId,
) -> (HashSet<&'a str>, HashSet<&'a str>) {
    let mut children: HashMap<&str, Vec<&str>> = HashMap::new();
    for (id, parents) in listed {
        for parent in parents {
            children.entry(parent.as_str()).or_default().push(id);
        }
    }
    let mut behind = HashSet::new();
    let mut from = vec![target.as_str()];
    while let Some(parent) = from.pop() {
        for &child in children.get(parent).into_iter().flatten() {
            if behind.insert(child) {
                from.push(child);
            }
        }
    }
    (listed.iter().map(|(id, _)| id.as_str()).collect(), behind)
}

/// The verdict a target that is `rel` to the cited commit can support,
/// through the proved [`settle`].
pub fn settled(v: Verdict, rel: Relation, rule: &str) -> Verdict {
    let kernel = word(&v);
    match settle(true, rel, kernel) {
        k if k == kernel => v,
        _ => Verdict::Unverifiable(format!(
            "target-behind: the target {rule} is an ancestor of the cited rev; fetch"
        )),
    }
}

/// The cited commit of a code citation (`rev=`) or a gate citation
/// (`rev=<repo>@<sha>`).
pub(super) fn cited_rev(cite: &Cite) -> Option<&str> {
    let rev = cite.rev.as_deref()?;
    Some(match cite.kind.as_deref() {
        Some("gate") => rev.split_once('@')?.1,
        _ => rev,
    })
}

/// Settle each verdict that says something changed against how its cited
/// commit relates to the target, for at most [`rename::REV_CAP`] distinct
/// cited commits per repository.
pub(super) fn behind(
    git: (&GitExecutable<'_>, &Ahead),
    git_dir: &Path,
    resolved: &Resolved,
    cites: &[Cite],
    found: Vec<(usize, Checked)>,
) -> Result<Vec<(usize, Checked)>> {
    let Some(target) = &resolved.commit else {
        return Ok(found);
    };
    let claimed = |i: &usize, checked: &Checked| {
        writfold_core::referent::claims_change(word(&checked.verdict))
            .then(|| cites.get(*i).and_then(cited_rev))
            .flatten()
    };
    let mut revs: Vec<&str> = Vec::new();
    for rev in found.iter().filter_map(|(i, checked)| claimed(i, checked)) {
        if revs.len() < rename::REV_CAP && !revs.contains(&rev) {
            revs.push(rev);
        }
    }
    let known = relations(git, git_dir, target, &revs)?;
    let mut out = Vec::new();
    for (i, mut checked) in found {
        if let Some(rev) = claimed(&i, &checked) {
            let rel = revs
                .iter()
                .position(|r| *r == rev)
                .and_then(|n| known.get(n));
            checked.verdict = match rel {
                Some(rel) => settled(checked.verdict, *rel, &resolved.rule),
                None => Verdict::Unverifiable(format!(
                    "relation-unchecked: over {} cited revs in this repository",
                    rename::REV_CAP
                )),
            };
        }
        out.push((i, checked));
    }
    Ok(out)
}
