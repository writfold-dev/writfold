//! The boxes of the calls the host plans: a commit and a new worktree.
use super::{CommitFacts, Detail, ProposalDetail, string};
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

/// A push's box (#858): the remote (URL with credentials masked), branch,
/// commits to be sent, hooks not run, and that this leaves the machine.
pub(super) fn pushing(detail: &mut Detail, call: &Call) {
    let Some(plan) = (call.commit.as_deref()).filter(|_| call.kind == crate::tool::Kind::Push)
    else {
        return;
    };
    let Some(push) = &plan.push else {
        return;
    };
    detail.rung = "publishing".to_owned();
    detail.does = format!("push {} to {}", push.branch, push.remote);
    detail.adds = "sends commits to a remote repository; this leaves this machine, made by the harness as you with hooks off".to_owned();
    detail.without = "nothing is pushed; nothing leaves this machine".to_owned();
    detail.change = (push.commits.iter())
        .map(|(id, subject)| format!("{id} {subject}"))
        .collect();
    let tip: String = push.tip.chars().take(7).collect();
    let commits = if push.commits.is_empty() {
        format!("tip {tip} (up to date or new remote branch)")
    } else {
        push.commits
            .iter()
            .map(|(id, subject)| format!("{id} {subject}"))
            .collect::<Vec<_>>()
            .join(" · ")
    };
    let mut rows = vec![
        ("remote", format!("{} · {}", push.remote, push.url)),
        ("branch", push.branch.clone()),
        ("tip", tip),
        ("commits", commits),
        ("leaves", "this leaves this machine".to_owned()),
    ];
    if !plan.hooks.is_empty() {
        rows.push(("hooks", format!("not run: {}", plan.hooks.join(", "))));
    }
    detail.commit = Some(CommitFacts { branch: None, rows });
}

/// A fast-forward's box (#1313): branch, from -> to, commits gained, hooks
/// not run; offers the same branch session approval as `commit`.
pub(super) fn forwarding(detail: &mut Detail, call: &Call) {
    let Some(plan) = (call.commit.as_deref()).filter(|_| call.kind == crate::tool::Kind::Forward)
    else {
        return;
    };
    let Some(fwd) = &plan.forward else {
        return;
    };
    detail.rung = "a commit".to_owned();
    detail.does = format!("fast-forward {} to {}", fwd.branch, fwd.target);
    detail.adds = "moves this branch forward locally to a commit already here, made by the harness as you with hooks off; nothing leaves this machine".to_owned();
    detail.without = "the branch stays where it is".to_owned();
    detail.change = (fwd.commits.iter())
        .map(|(id, subject)| format!("{id} {subject}"))
        .collect();
    let from: String = fwd.from.chars().take(7).collect();
    let to: String = fwd.to.chars().take(7).collect();
    let mut rows = vec![
        ("branch", fwd.branch.clone()),
        ("from", from),
        ("to", format!("{} · {to}", fwd.target)),
    ];
    if let Some(folder) = &plan.folder {
        rows.push(("repository", folder.clone()));
    }
    if !plan.hooks.is_empty() {
        rows.push(("hooks", format!("not run: {}", plan.hooks.join(", "))));
    }
    detail.commit = Some(CommitFacts {
        branch: Some(fwd.branch.clone()),
        rows,
    });
}

/// A script-proposed change's `merge` box (#1865): `merge · change:N,
/// proposed by a script`, exact files, place counts, and toggleable diff.
pub(super) fn proposing(detail: &mut Detail, call: &Call) {
    let Some(plan) = call.commit.as_deref() else {
        return;
    };
    let Some(prop) = &plan.proposal else {
        return;
    };
    detail.rung = "a proposed change".to_owned();
    detail.does = format!("merge · {}, proposed by a script", prop.id);
    detail.adds = "applies the proposed edits whole if no edited or read file has moved".to_owned();
    detail.without = "nothing changes".to_owned();
    detail.change = prop.diff.clone();
    detail.work_meta.proposal = Some(ProposalDetail {
        id: prop.id.clone(),
        why: prop.why.clone(),
        looks: prop.looks,
        total_places: prop.total_places,
        files: prop
            .files
            .iter()
            .map(|f| (f.path.clone(), f.places))
            .collect(),
    });
}
