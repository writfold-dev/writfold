//! The boxes of the calls the host plans: a commit and a new worktree.
use super::{CommitFacts, Detail, string};
use crate::tool::Call;

/// A commit's box: the message whole, the branch, each file, the parent and
/// the hooks that will not run.
pub(super) fn committing(detail: &mut Detail, call: &Call) {
    let Some(plan) = (call.commit.as_deref()).filter(|_| call.kind == crate::tool::Kind::Commit)
    else {
        return;
    };
    detail.does = match &plan.branch {
        Some(branch) => format!("make one local commit on {branch}"),
        None => "make one local commit on a detached HEAD".to_owned(),
    };
    let message = string(&call.args, "message").unwrap_or_default();
    detail.change = message.lines().skip(1).map(str::to_owned).collect();
    let files: Vec<String> = (plan.files.iter())
        .map(|(path, lines)| format!("{path} {lines}"))
        .collect();
    let mut rows = vec![("files", files.join(" · "))];
    if let Some(folder) = &plan.folder {
        rows.push(("repository", folder.clone()));
    }
    if plan.fresh.is_some() {
        let made = "new, made at the parent and switched to".to_owned();
        rows.push(("branch", made));
    }
    let parent = (plan.parent.as_deref()).map_or("none: the first commit".to_owned(), |id| {
        id.chars().take(7).collect()
    });
    rows.push(("parent", parent));
    if !plan.hooks.is_empty() {
        rows.push(("hooks", format!("not run: {}", plan.hooks.join(", "))));
    }
    detail.commit = Some(CommitFacts {
        branch: plan.branch.clone(),
        rows,
    });
}

/// A new worktree's box: the repository, the branch, the base and the path.
pub(super) fn adding(detail: &mut Detail, call: &Call) {
    let Some(plan) = (call.commit.as_deref()).filter(|_| call.kind == crate::tool::Kind::Worktree)
    else {
        return;
    };
    let Some(made) = &plan.made else {
        return;
    };
    let branch = plan.branch.clone().unwrap_or_default();
    detail.rung = "a new worktree".to_owned();
    detail.does = format!("make a new branch, {branch}, and its worktree");
    detail.adds = "a folder beside the repository, which becomes a work folder".to_owned();
    detail.without = "no worktree".to_owned();
    let base = (plan.parent.as_deref()).map_or_else(String::new, |id| id.chars().take(7).collect());
    let mut rows = vec![
        ("repository", made.repository.clone()),
        ("branch", format!("{branch}, new")),
        ("base", format!("{} · {base}", made.base)),
        ("path", made.path.clone()),
    ];
    if !plan.hooks.is_empty() {
        rows.push(("hooks", format!("not run: {}", plan.hooks.join(", "))));
    }
    detail.commit = Some(CommitFacts { branch: None, rows });
}
