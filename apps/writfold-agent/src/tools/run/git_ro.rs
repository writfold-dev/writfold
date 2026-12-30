//! Contained Git read-only directory `next:` line (#1313): when a contained
//! command fails because Git's own directory was read-only (even inside
//! compound shell lines such as `set -eu; cd ...; git ...`), the result ends
//! with one `next:` line naming `commit`, `worktree`, `forward`, or `push`
//! when the Git verb matches, else saying no tool of Writfold does it and
//! `outside` is the rung.

/// Whether the command's output indicates Git failed trying to write a
/// read-only Git directory or lock file.
fn git_dir_read_only(output: &str) -> bool {
    let lower = output.to_lowercase();
    let ro = lower.contains("read-only file system")
        || lower.contains("read only file system")
        || (lower.contains("permission denied")
            && (lower.contains(".git") || lower.contains(".lock")));
    if !ro {
        return false;
    }
    lower.contains(".git")
        || lower.contains(".lock")
        || lower.contains("unable to create")
        || lower.contains("could not lock")
        || lower.contains("cannot lock")
        || lower.contains("fatal:")
        || lower.contains("error:")
}

/// Choose the `next:` line for a contained command that failed because Git's
/// directory is read-only. Returns `None` if the failure does not look like
/// a read-only Git directory error or no `git` invocation appears in `command`.
pub(crate) fn next_line(command: &str, output: &str) -> Option<&'static str> {
    if !git_dir_read_only(output) {
        return None;
    }
    let invocations = writfold_core::command::read_invocations(command, "/", None);
    let mut saw_git = false;
    for (inv, _) in &invocations {
        let Some((sub, rest)) = writfold_harness::standings::git_subcommand(&inv.words) else {
            continue;
        };
        saw_git = true;
        match sub {
            "add" | "commit" => {
                return Some("next: use the commit tool (a contained command cannot write .git)\n");
            }
            "worktree" if rest.first().map(String::as_str) == Some("add") => {
                return Some(
                    "next: use the worktree tool (a contained command cannot write .git)\n",
                );
            }
            "merge" | "pull" if rest.iter().any(|w| w == "--ff-only") => {
                return Some(
                    "next: use the forward tool (a contained command cannot write .git)\n",
                );
            }
            "rebase"
                if !rest.iter().any(|w| {
                    matches!(
                        w.as_str(),
                        "-i" | "--interactive" | "--abort" | "--continue" | "--skip" | "--quit"
                    )
                }) =>
            {
                return Some(
                    "next: use the forward tool (a contained command cannot write .git)\n",
                );
            }
            "push" => {
                return Some("next: use the push tool (a contained command cannot write .git)\n");
            }
            _ => {}
        }
    }
    if !saw_git {
        return None;
    }
    Some(
        "next: no tool of Writfold does this Git write (a contained command cannot write .git); ask with \"outside\": true and a \"why\"\n",
    )
}

/// Append a `next:` line to `outcome` when a contained command failed because
/// Git's directory is read-only (#1313).
pub(crate) fn append_if_read_only(
    open: bool,
    failed: bool,
    command: &str,
    outcome: &mut writfold_harness::tool::Outcome,
) {
    if !open
        && failed
        && let Some(line) = next_line(command, &outcome.text)
    {
        if !outcome.text.ends_with('\n') {
            outcome.text.push('\n');
        }
        outcome.text.push_str(line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_matching_host_tool_inside_compound_shell_lines() {
        let err = "fatal: Unable to create '/repo/.git/index.lock': Read-only file system";
        assert_eq!(
            next_line("set -eu; cd /repo; git merge --ff-only main", err),
            Some("next: use the forward tool (a contained command cannot write .git)\n")
        );
        assert_eq!(
            next_line("cd /repo && git commit -m hi", err),
            Some("next: use the commit tool (a contained command cannot write .git)\n")
        );
        assert_eq!(
            next_line("set -e; git -C /repo worktree add ../wt", err),
            Some("next: use the worktree tool (a contained command cannot write .git)\n")
        );
        assert_eq!(
            next_line("git push origin main", err),
            Some("next: use the push tool (a contained command cannot write .git)\n")
        );
    }

    #[test]
    fn names_outside_when_no_writfold_tool_does_the_git_verb() {
        let err = "fatal: Unable to create '/repo/.git/index.lock': Read-only file system";
        let line = next_line("set -eu; cd /repo; git stash", err).unwrap_or("");
        assert!(line.contains("no tool of Writfold"), "{line}");
        assert!(line.contains("outside"), "{line}");
    }

    #[test]
    fn ignores_non_git_or_unrelated_failures() {
        assert_eq!(next_line("git status", "exit 1"), None);
        assert_eq!(
            next_line("touch /usr/bin/x", "touch: Read-only file system"),
            None
        );
    }
}
