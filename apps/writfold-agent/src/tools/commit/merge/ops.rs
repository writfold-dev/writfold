//! Helper operations for `merge` (#1738): argument parsing, tip CAS via
//! `native::change::cell::admit_cell`, conflict parsing, and Git inspection.
use super::super::git::{Git, runnable};
use std::collections::BTreeSet;
use writfold_core::native::change::Held;
use writfold_core::native::change::cell::{CellAdmit, CellStanding, CellWant, Rule, admit_cell};
use writfold_harness::id::AgentId;

const HOOKS: [&str; 3] = ["post-merge", "post-checkout", "reference-transaction"];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum MergeHow {
    Forward,
    Merge,
    Adopt,
    Change,
}

pub(super) struct MergeAsked {
    pub how: MergeHow,
    pub from: String,
    pub message: Option<String>,
    pub repository: Option<String>,
}

pub(super) fn asked(args: &str) -> Option<MergeAsked> {
    let value: serde_json::Value = serde_json::from_str(args).ok()?;
    let text = |key: &str| {
        value[key]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let from = text("from").or_else(|| text("to"))?;
    let how = match text("how").as_deref() {
        Some("forward") => MergeHow::Forward,
        Some("merge") => MergeHow::Merge,
        Some("adopt") => MergeHow::Adopt,
        Some("change") => MergeHow::Change,
        None if from.starts_with("change:") => MergeHow::Change,
        None if from.starts_with("agent:") => MergeHow::Adopt,
        _ => return None,
    };
    Some(MergeAsked {
        how,
        from,
        message: text("message"),
        repository: text("repository"),
    })
}

fn oid_tag(oid: &str) -> u64 {
    u64::from_str_radix(oid.get(..16).unwrap_or(oid), 16).unwrap_or(0)
}

/// Admit the ref preimage against `actual_tip` via `native::change::cell::admit_cell`.
pub(super) fn admit_tip(expected_tip: &str, actual_tip: &str) -> Result<(), String> {
    let want = CellWant::Digest(oid_tag(expected_tip));
    let standing = if actual_tip == expected_tip {
        CellStanding::Stands {
            digest: oid_tag(actual_tip),
            held: Held::Named(0),
            generation: 0,
        }
    } else {
        CellStanding::Moved
    };
    match admit_cell(true, want, Rule::Put, standing) {
        CellAdmit::Admit => Ok(()),
        CellAdmit::Refused(_) => Err(
            "HEAD moved since this merge was planned; nothing was changed; call merge again"
                .to_owned(),
        ),
    }
}

pub(super) fn parse_conflict_files(out: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(out);
    let mut lines = text.lines();
    let _tree = lines.next();
    let mut files = Vec::new();
    for line in lines {
        if line.is_empty() {
            break;
        }
        let path = line.trim();
        if !path.is_empty() && !files.iter().any(|p| p == path) {
            files.push(path.to_owned());
        }
    }
    files
}

pub(super) fn parse_child_id(from: &str) -> Option<AgentId> {
    let rest = from.strip_prefix("agent:").unwrap_or(from).trim();
    if let Ok(n) = rest.parse::<u32>() {
        return Some(AgentId(n));
    }
    rest.rsplit_once('#')
        .and_then(|(_, n)| n.parse::<u32>().ok())
        .map(AgentId)
}

pub(super) fn blocking_files(git: &Git, from: &str, to: &str) -> Result<Vec<String>, String> {
    let between = git.run(&[
        "diff-tree",
        "-r",
        "--name-only",
        "--no-commit-id",
        "-z",
        from,
        to,
    ])?;
    if !between.ok {
        return Err(format!("git diff-tree failed: {}", between.err));
    }
    let incoming: BTreeSet<String> = between.fields().into_iter().collect();
    if incoming.is_empty() {
        return Ok(Vec::new());
    }
    let mut dirty = BTreeSet::new();
    for cmd in [
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--ignore-submodules=all",
        ][..],
        &[
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "--no-renames",
            "--ignore-submodules=all",
        ][..],
        &["ls-files", "-z", "--others", "--exclude-standard"][..],
    ] {
        let said = git.run(cmd)?;
        if said.ok {
            dirty.extend(said.fields());
        }
    }
    Ok(incoming.intersection(&dirty).cloned().collect())
}

pub(super) fn commits_in_range(git: &Git, from: &str, to: &str) -> Vec<(String, String)> {
    let range = format!("{from}..{to}");
    git.run(&["log", "--format=%h\t%s", "-n", "50", &range])
        .ok()
        .filter(|s| s.ok)
        .map(|s| {
            s.line()
                .lines()
                .filter_map(|line| {
                    let (id, subj) = line.split_once('\t')?;
                    Some((id.to_owned(), subj.to_owned()))
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn hooks_of(git: &Git) -> Result<Vec<String>, String> {
    let hooks_at = git.hooks_dir()?;
    Ok((HOOKS.iter())
        .filter(|name| runnable(&hooks_at.join(name)))
        .map(|name| (*name).to_owned())
        .chain(git.silenced().map(|name| format!("{name} (configured)")))
        .collect())
}

/// Resolve checked-out branch, current HEAD OID, and target commit OID for a
/// local `forward` or `merge` call, validating ancestry and dirty files.
pub(super) fn resolve_ref_pair(
    git: &mut Git,
    asked: &MergeAsked,
) -> Result<(String, String, String), String> {
    let on = git.run(&["symbolic-ref", "-q", "--short", "HEAD"])?;
    if !on.ok || on.line().is_empty() {
        return Err("HEAD is detached: merge needs a checked-out branch".to_owned());
    }
    let branch = on.line();
    let head = git.run(&["rev-parse", "-q", "--verify", "HEAD"])?;
    if !head.ok {
        return Err("HEAD does not name a commit yet".to_owned());
    }
    let from_oid = head.line();
    let spec = format!("{}^{{commit}}", asked.from);
    let target = git.run(&["rev-parse", "-q", "--verify", "--end-of-options", &spec])?;
    if !target.ok {
        return Err(format!(
            "`{}` is not a commit that is here locally",
            asked.from
        ));
    }
    let to_oid = target.line();
    if from_oid == to_oid {
        return Err(format!("{branch} is already at `{}`", asked.from));
    }
    if asked.how == MergeHow::Forward {
        if !git
            .run(&["merge-base", "--is-ancestor", &from_oid, &to_oid])?
            .ok
        {
            let sf: String = from_oid.chars().take(7).collect();
            let st: String = to_oid.chars().take(7).collect();
            return Err(format!(
                "{branch} ({sf}) is not an ancestor of `{}` ({st}): not a fast-forward",
                asked.from
            ));
        }
    } else if git
        .run(&["merge-base", "--is-ancestor", &to_oid, &from_oid])?
        .ok
    {
        return Err(format!(
            "`{}` is already an ancestor of {branch}",
            asked.from
        ));
    }
    let blocking = blocking_files(git, &from_oid, &to_oid)?;
    if !blocking.is_empty() {
        return Err(format!(
            "changed files stand in the way of merge: {}",
            blocking.join(", ")
        ));
    }
    Ok((branch, from_oid, to_oid))
}

/// Compute the merged tree and build an off-ref merge commit via `commit-tree`.
pub(super) fn build_off_ref_merge(
    claimed: &writfold_harness::claim::Claimed,
    git: &Git,
    (from_oid, to_oid, message): (&str, &str, &str),
) -> Result<String, String> {
    let merged = git.change(
        claimed,
        &[
            "merge-tree",
            "--write-tree",
            "--name-only",
            from_oid,
            to_oid,
        ],
    )?;
    if !merged.ok {
        let files = parse_conflict_files(&merged.out);
        let names = if files.is_empty() {
            merged.err.clone()
        } else {
            files.join(", ")
        };
        return Err(format!(
            "merge conflict: nothing was changed; conflicting files: {names}"
        ));
    }
    let tree_oid = String::from_utf8_lossy(&merged.out)
        .lines()
        .next()
        .unwrap_or_default()
        .trim()
        .to_owned();
    if tree_oid.is_empty() {
        return Err("git merge-tree produced no tree".to_owned());
    }
    let built = git.fed(
        claimed,
        &[
            "commit-tree",
            &tree_oid,
            "-p",
            from_oid,
            "-p",
            to_oid,
            "-F",
            "-",
        ],
        message,
    )?;
    if !built.ok {
        return Err(format!("git commit-tree failed: {}", built.err));
    }
    Ok(built.line())
}
