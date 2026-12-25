//! The messages of the commits behind a pathspec, and the paths each
//! touched, for links from commit trailers (#31).
//!
//! One `log` spawn, newest first. Nothing here fetches or writes; whether
//! the walk was whole (a shallow clone, the limit) is the caller's.
use super::kb::{KbRepository, read};
use super::{GitBudgets, GitError, GitExecutable};
use std::sync::atomic::AtomicBool;

/// One commit: its ID, its whole message, and the paths it touched
/// (repository-relative).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KbMessage {
    pub id: String,
    pub message: String,
    pub paths: Vec<String>,
}

/// What to walk: from which commit, over which pathspec, following one
/// file's renames or not, and how many commits at most.
#[derive(Clone, Copy, Debug)]
pub struct KbWalk<'a> {
    pub from: &'a str,
    pub pathspec: &'a str,
    pub follow: bool,
    pub limit: usize,
}

/// Up to `walk.limit` commits reachable from `walk.from` that touch the
/// pathspec, newest first, each with its message and touched paths.
pub fn kb_history(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    walk: KbWalk<'_>,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<Vec<KbMessage>, GitError> {
    let count = format!("--max-count={}", walk.limit);
    let mut args = vec![
        "log",
        "--no-color",
        "-z",
        "--name-only",
        "--format=%x1e%H%x1f%B%x1f",
        count.as_str(),
    ];
    if walk.follow {
        args.push("--follow");
    }
    args.extend(["--end-of-options", walk.from, "--", walk.pathspec]);
    let output = read(executable, repository, &args, &[], budgets, cancelled)?;
    parse(&String::from_utf8_lossy(&output))
}

/// `\x1e<id>\x1f<message>\x1f\0\n<path>\0<path>\0…` per commit.
fn parse(text: &str) -> Result<Vec<KbMessage>, GitError> {
    text.split('\u{1e}')
        .filter(|chunk| !chunk.is_empty())
        .map(|chunk| {
            let mut parts = chunk.splitn(3, '\u{1f}');
            match (parts.next(), parts.next(), parts.next()) {
                (Some(id), Some(message), Some(names)) => Ok(KbMessage {
                    id: id.to_owned(),
                    message: message.to_owned(),
                    paths: names
                        .split('\0')
                        .map(|name| name.trim_start_matches('\n'))
                        .filter(|name| !name.is_empty())
                        .map(str::to_owned)
                        .collect(),
                }),
                _ => Err(GitError::Malformed("log entry")),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{KbMessage, parse};

    #[test]
    fn reads_each_commit_with_its_message_and_paths() -> Result<(), Box<dyn std::error::Error>> {
        let text = "\u{1e}aaa\u{1f}subject\n\nRefs #3\n\u{1f}\0\nkb/a.md\0kb/b c.md\0\
                    \u{1e}bbb\u{1f}second\n\u{1f}\0\nkb/a.md\0";
        let found = parse(text)?;
        assert_eq!(
            found,
            vec![
                KbMessage {
                    id: "aaa".into(),
                    message: "subject\n\nRefs #3\n".into(),
                    paths: vec!["kb/a.md".into(), "kb/b c.md".into()],
                },
                KbMessage {
                    id: "bbb".into(),
                    message: "second\n".into(),
                    paths: vec!["kb/a.md".into()],
                },
            ]
        );
        assert!(parse("")?.is_empty());
        assert!(parse("\u{1e}only-an-id").is_err());
        Ok(())
    }
}
