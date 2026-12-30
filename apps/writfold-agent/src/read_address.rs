//! Address resolution for `read` (#1743): maps one read target to its store
//! and cell (`path`, `git:REV:PATH`, `kb:ID`, `agent:N`, `task:N`, `result:N`)
//! and refuses unknown `<scheme>:` prefixes with the list of known schemes.
use std::path::{Component, Path};
use writfold_harness::id::{AgentId, CallId};

/// Known read address schemes, named in refusal messages.
pub const KNOWN: &str = "path, git:<rev>:<path>, kb:<id>, agent:<id>, task:<id>, result:<id>";

/// The store and cell a `read` subject names.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Address {
    /// A file in the work tree, a work folder, or beyond the trees.
    File(String),
    /// A subagent's transcript folded from the session journal (`agent:N`).
    Agent(AgentId),
    /// Retained output cut from an earlier tool call (`result:N`).
    Result(CallId),
    /// Background task output snapshot (`task:N`).
    Task(u64),
    /// A blob or folder listing at a Git revision (`git:REV:PATH`).
    Git {
        rev: String,
        path: String,
        folder: bool,
    },
    /// A knowledge-base record, as `kb context ID` renders it (`kb:ID`).
    Kb(String),
}

/// Split `<scheme>:<rest>` when the prefix before `:` looks like an address
/// scheme (ASCII letter followed by letters, digits, `-`, or `_`, with no path
/// separator or `.`).
fn split_scheme(subject: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = subject.split_once(':')?;
    let mut chars = scheme.chars();
    let first = chars.next()?;
    let ok = first.is_ascii_alphabetic()
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    ok.then_some((scheme, rest))
}

fn parse_git(subject: &str, rest: &str) -> Result<Address, String> {
    let Some((rev, raw_path)) = rest.split_once(':') else {
        return Err(format!(
            "error: invalid git address {subject:?}; next: use git:<rev>:<path> (append '/' to list a folder)"
        ));
    };
    let rev_bad = rev.is_empty()
        || rev.starts_with('-')
        || rev.chars().any(|c| c.is_whitespace() || c.is_control());
    if rev_bad {
        return Err(format!(
            "error: invalid git revision in {subject:?}; next: use git:<rev>:<path>"
        ));
    }
    if raw_path.is_empty() || raw_path.contains('\0') {
        return Err(format!(
            "error: missing path in git address {subject:?}; next: use git:<rev>:<path> (or git:<rev>:/ for the root folder)"
        ));
    }
    if raw_path == "/" {
        return Ok(Address::Git {
            rev: rev.to_owned(),
            path: String::new(),
            folder: true,
        });
    }
    if raw_path.starts_with('/') {
        return Err(format!(
            "error: git path in {subject:?} must be relative to the work tree; next: use git:{rev}:{}",
            raw_path.trim_start_matches('/')
        ));
    }
    let unsafe_part = Path::new(raw_path).components().any(|part| {
        matches!(
            part,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    });
    if unsafe_part {
        return Err(format!(
            "error: git path in {subject:?} cannot climb out of the tree; next: use a path relative to the work tree"
        ));
    }
    let folder = raw_path.ends_with('/');
    let clean = raw_path.trim_end_matches('/');
    if clean.is_empty() {
        return Err(format!(
            "error: invalid git path in {subject:?}; next: use git:<rev>:<path>"
        ));
    }
    Ok(Address::Git {
        rev: rev.to_owned(),
        path: clean.to_owned(),
        folder,
    })
}

fn parse_kb(subject: &str, rest: &str) -> Result<Address, String> {
    let id = rest.trim();
    let bad = id.is_empty()
        || id.starts_with('-')
        || id.chars().any(|c| c.is_whitespace() || c.is_control());
    if bad {
        return Err(format!(
            "error: invalid kb address {subject:?}; next: use kb:<record-id>"
        ));
    }
    Ok(Address::Kb(id.to_owned()))
}

/// Resolve a `read` subject to its store and cell.
pub fn resolve(subject: &str) -> Result<Address, String> {
    let Some((scheme, rest)) = split_scheme(subject) else {
        return Ok(Address::File(subject.to_owned()));
    };
    match scheme {
        "agent" => rest
            .parse::<u32>()
            .map(AgentId)
            .map(Address::Agent)
            .map_err(|_| {
                format!("error: invalid agent address {subject:?}; next: use agent:<number>")
            }),
        "result" => rest
            .parse::<u64>()
            .map(CallId)
            .map(Address::Result)
            .map_err(|_| {
                format!("error: invalid result address {subject:?}; next: use result:<number>")
            }),
        "task" => rest.parse::<u64>().map(Address::Task).map_err(|_| {
            format!("error: invalid task address {subject:?}; next: use task:<number>")
        }),
        "git" => parse_git(subject, rest),
        "kb" => parse_kb(subject, rest),
        _ => Err(format!(
            "error: unknown read address {subject:?}; next: use one of {KNOWN}"
        )),
    }
}

/// Whether `subject` carries an address scheme (known or unknown) rather than
/// being a plain filesystem path.
pub fn is_addressed(subject: &str) -> bool {
    !matches!(resolve(subject), Ok(Address::File(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_all_known_address_schemes_and_plain_paths() {
        assert_eq!(
            resolve("src/config.rs"),
            Ok(Address::File("src/config.rs".into()))
        );
        assert_eq!(
            resolve("dir/a:b.rs"),
            Ok(Address::File("dir/a:b.rs".into()))
        );
        assert_eq!(resolve("./a:b.rs"), Ok(Address::File("./a:b.rs".into())));
        assert_eq!(resolve("agent:3"), Ok(Address::Agent(AgentId(3))));
        assert_eq!(resolve("result:7"), Ok(Address::Result(CallId(7))));
        assert_eq!(resolve("task:2"), Ok(Address::Task(2)));
        assert_eq!(
            resolve("git:HEAD~1:src/config.rs"),
            Ok(Address::Git {
                rev: "HEAD~1".into(),
                path: "src/config.rs".into(),
                folder: false,
            })
        );
        assert_eq!(
            resolve("git:HEAD~1:src/"),
            Ok(Address::Git {
                rev: "HEAD~1".into(),
                path: "src".into(),
                folder: true,
            })
        );
        assert_eq!(
            resolve("git:HEAD:/"),
            Ok(Address::Git {
                rev: "HEAD".into(),
                path: String::new(),
                folder: true,
            })
        );
        assert_eq!(
            resolve("kb:harbor-api"),
            Ok(Address::Kb("harbor-api".into()))
        );
    }

    #[test]
    fn refuses_unknown_schemes_naming_known_ones_and_malformed_addresses() {
        for bad in ["foo:bar", "http://example.com", "svn:1:a.rs"] {
            let err = resolve(bad).err().unwrap_or_default();
            assert!(err.contains("unknown read address"), "{bad}: {err}");
            for known in [
                "git:<rev>:<path>",
                "kb:<id>",
                "agent:<id>",
                "task:<id>",
                "result:<id>",
            ] {
                assert!(err.contains(known), "{bad} missing {known}: {err}");
            }
        }
        for bad in [
            "git:HEAD",
            "git::a.rs",
            "git:-x:a.rs",
            "git:HEAD:",
            "git:HEAD:/etc/passwd",
            "git:HEAD:../secret",
            "kb:",
            "kb:--all",
            "kb:a b",
            "agent:abc",
            "task:abc",
            "result:abc",
        ] {
            assert!(resolve(bad).is_err(), "{bad} should be refused");
        }
    }
}
