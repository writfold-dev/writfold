//! Git subcommand classification for contained commands (#853, #858, #1313).

/// The two apart, as (commit, push). A `git` whose subcommand is not plain
/// text counts as a push, the farther of them.
pub fn posted(command: &str) -> (bool, bool) {
    let words = |text: &[&str]| -> Vec<String> { text.iter().map(|w| (*w).to_owned()).collect() };
    let (commit, push) = (words(&["git", "commit"]), words(&["git", "push"]));
    let read = writfold_core::command::read_invocations(command, "/", None);
    let commits =
        (read.iter()).any(|(inv, _)| writfold_core::command::matches(&commit, &inv.words));
    let pushes = read.iter().any(|(inv, expands)| {
        writfold_core::command::matches(&push, &inv.words)
            || (inv.words.first().is_some_and(|name| name == "git")
                && expands.get(1).copied().unwrap_or(false))
    });
    (commits, pushes)
}

/// Whether a command line stages or commits by hand (#853).
pub fn commits_by_hand(command: &str) -> bool {
    let words = |text: &[&str]| -> Vec<String> { text.iter().map(|w| (*w).to_owned()).collect() };
    let (add, commit) = (words(&["git", "add"]), words(&["git", "commit"]));
    writfold_core::command::read_invocations(command, "/", None)
        .iter()
        .any(|(inv, _)| {
            writfold_core::command::matches(&add, &inv.words)
                || writfold_core::command::matches(&commit, &inv.words)
        })
}

/// Whether a command line adds a worktree by hand (#1294).
pub fn adds_a_worktree(command: &str) -> bool {
    let add: Vec<String> = ["git", "worktree", "add"].map(str::to_owned).to_vec();
    writfold_core::command::read_invocations(command, "/", None)
        .iter()
        .any(|(inv, _)| writfold_core::command::matches(&add, &inv.words))
}

/// Whether a command line pushes by hand (#858).
pub fn pushes_by_hand(command: &str) -> bool {
    let push: Vec<String> = ["git", "push"].map(str::to_owned).to_vec();
    writfold_core::command::read_invocations(command, "/", None)
        .iter()
        .any(|(inv, _)| writfold_core::command::matches(&push, &inv.words))
}

/// Strip leading `git` global options (`-C dir`, `-c k=v`, `--git-dir=...`,
/// etc.) and return `(subcommand, subcommand_args)` for a `git` invocation.
pub fn git_subcommand(words: &[String]) -> Option<(&str, &[String])> {
    let first = words.first()?.rsplit('/').next()?;
    if first != "git" {
        return None;
    }
    let mut i = 1;
    while let Some(word) = words.get(i).map(String::as_str) {
        match word {
            "-C" | "-c" | "--git-dir" | "--work-tree" | "--namespace" | "--exec-path"
            | "--config-env" => {
                i = i.saturating_add(2);
            }
            w if w.starts_with('-') => {
                i = i.saturating_add(1);
            }
            sub => return Some((sub, words.get(i.saturating_add(1)..).unwrap_or_default())),
        }
    }
    None
}

/// Whether a command line fast-forwards by hand (`git merge --ff-only`,
/// `git pull --ff-only`, or non-interactive `git rebase`) (#1313).
pub fn forwards_by_hand(command: &str) -> bool {
    writfold_core::command::read_invocations(command, "/", None)
        .iter()
        .any(|(inv, _)| {
            let Some((sub, rest)) = git_subcommand(&inv.words) else {
                return false;
            };
            match sub {
                "merge" | "pull" => rest.iter().any(|w| w == "--ff-only"),
                "rebase" => !rest.iter().any(|w| {
                    matches!(
                        w.as_str(),
                        "-i" | "--interactive" | "--abort" | "--continue" | "--skip" | "--quit"
                    )
                }),
                _ => false,
            }
        })
}

/// Pre-box refusal `(reason, next)` for a contained Git command that has a
/// dedicated host tool (#853, #858, #1294, #1313).
pub(crate) fn contained_git_refusal(command: &str) -> Option<(&'static str, &'static str)> {
    if commits_by_hand(command) {
        return Some((
            "a contained command cannot write `.git`: a commit is made by the `commit` tool",
            "use the commit tool",
        ));
    }
    if pushes_by_hand(command) {
        return Some((
            "a contained command cannot push: a push is made by the `push` tool",
            "use the push tool",
        ));
    }
    if forwards_by_hand(command) {
        return Some((
            "a contained command cannot write `.git`: a fast-forward is made by the `forward` tool",
            "use the forward tool",
        ));
    }
    if adds_a_worktree(command) {
        return Some((
            "a contained command cannot write `.git`: a worktree is made by the `worktree` tool",
            "use the worktree tool",
        ));
    }
    None
}
