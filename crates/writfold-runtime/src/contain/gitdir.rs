//! Where Git keeps the state of a work tree whose `.git` is a file: a linked
//! worktree or a submodule (#845). The file can name any folder, and the
//! sandbox binds what this answers, so it is believed only when the folder is
//! a Git directory that names this work tree back. A project that arrives
//! with a `.git` file pointing at a private folder gets nothing.
use std::path::{Path, PathBuf};

/// `text` as a path, relative to `base`, resolved.
fn at(base: &Path, text: &str) -> Option<PathBuf> {
    std::fs::canonicalize(base.join(text.trim())).ok()
}

/// A folder that holds a repository's objects and references.
fn is_store(dir: &Path) -> bool {
    dir.join("HEAD").is_file() && dir.join("objects").is_dir() && dir.join("refs").is_dir()
}

/// The `worktree` a submodule's configuration names.
fn worktree_of(git: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(git.join("config")).ok()?;
    let value = text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "worktree").then(|| value.trim().trim_matches('"'))
    })?;
    at(git, value)
}

/// The Git directories outside `tree` that Git needs to read it: none for a
/// main checkout, one for a submodule, and for a linked worktree its own and
/// the one it shares.
pub fn outside(tree: &Path) -> Vec<PathBuf> {
    found(tree).unwrap_or_default()
}

fn found(tree: &Path) -> Option<Vec<PathBuf>> {
    let pointer = tree.join(".git");
    if !std::fs::symlink_metadata(&pointer).ok()?.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(&pointer).ok()?;
    let git = at(tree, text.strip_prefix("gitdir:")?)?;
    let tree = std::fs::canonicalize(tree).ok()?;
    let Ok(shared) = std::fs::read_to_string(git.join("commondir")) else {
        return (is_store(&git) && worktree_of(&git)? == tree).then(|| vec![git]);
    };
    let common = at(&git, &shared)?;
    let back = at(&git, &std::fs::read_to_string(git.join("gitdir")).ok()?)?;
    // A linked worktree's directory is `worktrees/NAME` in the shared one.
    let placed = git.parent() == Some(common.join("worktrees").as_path());
    (placed && back == tree.join(".git") && is_store(&common)).then(|| vec![common, git])
}

/// The remotes in the Git configuration a contained command can read whose
/// address holds a secret, by name: the operator is told, never shown it.
pub fn remotes_with_a_secret(tree: &Path) -> Vec<String> {
    let place = outside(tree).into_iter().next();
    let config = place.unwrap_or_else(|| tree.join(".git")).join("config");
    std::fs::read_to_string(config).map_or_else(|_| Vec::new(), |text| secrets_in(&text))
}

/// The remote sections of `config` with an address that holds a secret.
fn secrets_in(config: &str) -> Vec<String> {
    let (mut section, mut found) = (None, Vec::new());
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line
                .strip_prefix("[remote \"")
                .and_then(|rest| rest.split_once("\"]"))
                .map(|(name, _)| name.to_owned());
            continue;
        }
        let secret = line.split_once('=').is_some_and(|(key, value)| {
            ["url", "pushurl"].contains(&key.trim()) && holds_secret(value.trim())
        });
        if let Some(name) = section.as_ref()
            && secret
            && !found.contains(name)
        {
            found.push(name.clone());
        }
    }
    found
}

/// Whether `text` names a URL with a sign-in in it: a password, any user
/// over HTTP, or a token in the query. A user name over SSH is not one. For
/// a repository that is about to be shown, so the wider answer.
pub fn names_a_sign_in(text: &str) -> bool {
    let words = text.split(|c: char| c.is_whitespace() || c == '"' || c == '\'');
    words
        .filter_map(|word| word.split_once("://"))
        .any(|(scheme, rest)| {
            let host = rest.split(['/', '?', '#']).next().unwrap_or("");
            let user = host.rsplit_once('@').map(|(user, _)| user);
            let token = rest.split_once('?').is_some_and(|(_, query)| {
                query.split('&').any(|part| {
                    part.split_once('=')
                        .is_some_and(|(key, _)| key.ends_with("token"))
                })
            });
            token
                || user.is_some_and(|user| {
                    scheme.ends_with("http") || scheme.ends_with("https") || user.contains(':')
                })
        })
}

/// `scheme://user:secret@host`, or a token in the user's place over HTTP.
fn holds_secret(url: &str) -> bool {
    let Some((scheme, rest)) = url.trim_matches('"').split_once("://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("");
    let Some((user, _)) = host.rsplit_once('@') else {
        return false;
    };
    match user.split_once(':') {
        Some((_, secret)) => !secret.is_empty(),
        None => scheme.starts_with("http") && user.len() >= 20,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    use crate::testdir::Dir;

    type TestResult = Result<(), String>;

    fn git(cwd: &Path, args: &[&str]) -> TestResult {
        let done = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(["-c", "protocol.file.allow=always"])
            .args(args)
            .current_dir(cwd)
            .output()
            .map_err(|e| e.to_string())?;
        if done.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&done.stderr).into_owned())
        }
    }

    /// A repository under a folder that goes when the first value is
    /// dropped, and that folder's real path.
    fn scratch(name: &str) -> Result<(Dir, PathBuf), String> {
        let held = Dir::new(&format!("gitdir-{name}")).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(held.join("main")).map_err(|e| e.to_string())?;
        let dir = std::fs::canonicalize(&held).map_err(|e| e.to_string())?;
        git(&dir.join("main"), &["init", "-q"])?;
        git(
            &dir.join("main"),
            &["commit", "-q", "--allow-empty", "-m", "one"],
        )?;
        Ok((held, dir))
    }

    #[test]
    fn a_worktree_and_a_submodule_name_their_directories_and_a_main_checkout_none() -> TestResult {
        let (_held, dir) = scratch("kinds")?;
        let main = dir.join("main");
        assert_eq!(outside(&main), Vec::<PathBuf>::new());
        git(&main, &["worktree", "add", "-q", "../side"])?;
        let common = main.join(".git");
        assert_eq!(
            outside(&dir.join("side")),
            [common.clone(), common.join("worktrees/side")]
        );
        std::fs::create_dir(dir.join("outer")).map_err(|e| e.to_string())?;
        let outer = dir.join("outer");
        git(&outer, &["init", "-q"])?;
        git(&outer, &["submodule", "--quiet", "add", "../main", "inner"])?;
        assert_eq!(
            outside(&outer.join("inner")),
            [outer.join(".git/modules/inner")]
        );
        Ok(())
    }

    #[test]
    fn a_remote_whose_address_holds_a_secret_is_named() {
        let config = "[remote \"origin\"]\n\turl = https://me:hunter2@host/r.git\n\tpushurl = https://me:x@host/r\n\
            [remote \"token\"]\n\turl = https://ghp_0123456789abcdef0123@host/r\n\
            [remote \"ssh\"]\n\turl = ssh://git@host/r\n[remote \"scp\"]\n\turl = git@host:me/r.git\n\
            [remote \"user\"]\n\turl = https://me@host/r\n[remote \"path\"]\n\turl = https://host/a:b@c\n\
            [branch \"main\"]\n\turl = https://me:x@host/r\n";
        assert_eq!(secrets_in(config), ["origin", "token"]);
    }

    #[test]
    fn a_url_with_a_sign_in_is_seen_in_git_files() {
        for text in [
            "4737f2e\t\thttps://me:hunter2@host/r.git",
            "4737f2e\t\tbranch 'main' of https://me@host/r",
            "\turl = \"https://ghp_0123456789abcdef0123@host/r\"",
            "url = ssh://me:hunter2@host/r",
            "https://host/r?private_token=abc",
        ] {
            assert!(names_a_sign_in(text), "{text}");
        }
        for text in [
            "4737f2e\t\thttps://host/r.git",
            "url = ssh://git@host/r",
            "git@host:me/r.git",
            "file:///tmp/a@b",
            "[core]\n\tbare = true",
        ] {
            assert!(!names_a_sign_in(text), "{text}");
        }
    }

    #[test]
    fn a_pointer_to_a_folder_that_does_not_name_this_tree_back_is_not_believed() -> TestResult {
        let (_held, dir) = scratch("forged")?;
        let write = |path: PathBuf, text: String| {
            let _ = path.parent().map(std::fs::create_dir_all);
            std::fs::write(path, text).map_err(|e| e.to_string())
        };
        // A private folder, another repository, and another tree's worktree.
        write(dir.join("private/key"), "secret".into())?;
        git(&dir.join("main"), &["worktree", "add", "-q", "../side"])?;
        for (at, target) in ["private", "main/.git", "main/.git/worktrees/side"]
            .iter()
            .enumerate()
        {
            let tree = dir.join(format!("forged{at}"));
            write(tree.join(".git"), format!("gitdir: ../{target}\n"))?;
            assert_eq!(outside(&tree), Vec::<PathBuf>::new(), "{target}");
        }
        Ok(())
    }
}
