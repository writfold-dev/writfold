//! Where Git keeps the state of a work tree whose `.git` is a file: a linked
//! worktree or a submodule (#845). The file can name any folder, and the
//! sandbox binds what this answers, so it is believed only when the folder is
//! a Git directory that names this work tree back. A project that arrives
//! with a `.git` file pointing at a private folder gets nothing.
use crate::gitconfig::{self, Config};
use rustix::fs::{Mode, OFlags};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// `text` as a path, relative to `base`, resolved.
fn at(base: &Path, text: &str) -> Option<PathBuf> {
    std::fs::canonicalize(base.join(text.trim())).ok()
}

/// A folder that holds a repository's objects and references.
fn is_store(dir: &Path) -> bool {
    dir.join("HEAD").is_file() && dir.join("objects").is_dir() && dir.join("refs").is_dir()
}

/// Whether `dir` is Git's state by what it holds, whatever its name: a
/// repository's store (a bare one too), or a linked worktree's own.
pub fn is_git_state(dir: &Path) -> bool {
    is_store(dir) || (dir.join("HEAD").is_file() && dir.join("commondir").is_file())
}

/// The `worktree` a submodule's configuration names.
fn worktree_of(git: &Path) -> Option<PathBuf> {
    let config = gitconfig::read(&text_of(&gitconfig::file(git)).ok()?);
    if !config.whole() {
        return None;
    }
    let (_, _, value) = config
        .variables()
        .filter(|(at, key, _)| at.name == "core" && at.sub.is_none() && *key == "worktree")
        .last()?;
    at(git, value?)
}

/// The Git directories outside `tree` that Git needs to read it: none for a
/// main checkout, one for a submodule, and for a linked worktree its own and
/// the one it shares.
pub fn outside(tree: &Path) -> Vec<PathBuf> {
    found(tree).unwrap_or_default()
}

/// The Git directories of the repository `folder` lies in: its `.git`, or
/// those [`outside`] the work tree when that is a file.
pub fn holding(folder: &Path) -> Vec<PathBuf> {
    let Some(top) = (folder.ancestors()).find(|at| at.join(".git").exists()) else {
        return Vec::new();
    };
    let own = top.join(".git");
    match own.is_dir() {
        true => std::fs::canonicalize(own).into_iter().collect(),
        false => outside(top),
    }
}

fn found(tree: &Path) -> Option<Vec<PathBuf>> {
    let pointer = tree.join(".git");
    if !std::fs::symlink_metadata(&pointer).ok()?.is_file() {
        return None;
    }
    let text = text_of(&pointer).ok()?;
    let git = at(tree, text.strip_prefix("gitdir:")?)?;
    let tree = std::fs::canonicalize(tree).ok()?;
    let Ok(shared) = text_of(&git.join("commondir")) else {
        return (is_store(&git) && worktree_of(&git)? == tree).then(|| vec![git]);
    };
    let common = at(&git, &shared)?;
    let back = at(&git, &text_of(&git.join("gitdir")).ok()?)?;
    // A linked worktree's directory is `worktrees/NAME` in the shared one.
    let placed = git.parent() == Some(common.join("worktrees").as_path());
    (placed && back == tree.join(".git") && is_store(&common)).then(|| vec![common, git])
}

/// What [`remotes_with_a_secret`] found.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Exposed {
    /// The remotes, by name, whose address holds a secret.
    pub remotes: Vec<String>,
    /// Some of the configuration was not read: a remote there is not named.
    pub partly: bool,
}

/// The remotes whose address holds a secret in the Git configuration a
/// contained command can read: the repository's own file and the files it
/// includes, where the sandbox shows them. The operator is told the names,
/// never an address.
pub fn remotes_with_a_secret(tree: &Path) -> Exposed {
    let dirs = outside(tree);
    let config = gitconfig::file(dirs.first().unwrap_or(&tree.join(".git")));
    let resolved = |path: &Path| std::fs::canonicalize(path).ok();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    // What the sandbox binds back, and what it replaces or makes anew.
    let bound = resolved(tree).into_iter().chain(dirs).collect();
    let mut hidden = super::sockets::hidden();
    hidden.extend(["/tmp", "/proc", "/dev"].map(PathBuf::from));
    hidden.extend(home.as_deref().and_then(resolved));
    let mut walk = Walk {
        bound,
        hidden,
        home: home.as_deref().and_then(Path::to_str),
        seen: HashSet::new(),
        asked: HashSet::new(),
        includes: INCLUDED,
        bytes: WALK,
        found: Exposed::default(),
    };
    walk.visit(&config, 0);
    walk.found
}

/// The most of one configuration or pointer file that is read.
const LIMIT: u64 = 1 << 20;

/// What one walk over a configuration's includes may cost: how deep, how
/// many files, how many include lines and how many bytes.
const DEEP: usize = 5;
const FILES: usize = 32;
const INCLUDED: usize = 256;
const WALK: u64 = 4 << 20;

/// The text of the regular file `path` leads to, no longer than [`LIMIT`].
/// It is opened without waiting and the opened file is looked at, and no
/// more than the limit is read from it whatever size it states.
fn text_of(path: &Path) -> std::io::Result<String> {
    use std::io::Read as _;
    let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC;
    let file = std::fs::File::from(rustix::fs::open(path, flags, Mode::empty())?);
    if !file.metadata()?.is_file() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let mut text = String::new();
    let read = file
        .take(LIMIT.saturating_add(1))
        .read_to_string(&mut text)?;
    if u64::try_from(read).map_or(true, |read| read > LIMIT) {
        return Err(std::io::ErrorKind::FileTooLarge.into());
    }
    Ok(text)
}

struct Walk<'a> {
    bound: Vec<PathBuf>,
    hidden: Vec<PathBuf>,
    home: Option<&'a str>,
    seen: HashSet<PathBuf>,
    /// The paths include lines have named: the same one again costs nothing.
    asked: HashSet<PathBuf>,
    includes: usize,
    bytes: u64,
    found: Exposed,
}

impl Walk<'_> {
    /// Whether a contained command sees the file at the resolved path `real`.
    fn shown(&self, real: &Path) -> bool {
        let under = |places: &[PathBuf]| places.iter().any(|p| real.starts_with(p));
        under(&self.bound) || !under(&self.hidden)
    }

    fn visit(&mut self, file: &Path, depth: usize) {
        // A file that is not there is one Git passes over too.
        let Ok(real) = std::fs::canonicalize(file) else {
            return;
        };
        if !self.shown(&real) || !self.seen.insert(real.clone()) {
            return;
        }
        if self.seen.len() > FILES || self.bytes == 0 {
            self.found.partly = true;
            return;
        }
        let Ok(text) = text_of(&real) else {
            self.found.partly = true;
            return;
        };
        let length = u64::try_from(text.len()).unwrap_or(u64::MAX);
        self.bytes = self.bytes.saturating_sub(length);
        let config = gitconfig::read(&text);
        secrets_in(&config, &mut self.found.remotes);
        for value in config.includes() {
            let target = gitconfig::included(file, value, self.home);
            if self.asked.contains(&target) {
                continue;
            }
            if depth == DEEP || self.includes == 0 {
                self.found.partly = true;
                return;
            }
            self.includes = self.includes.saturating_sub(1);
            self.asked.insert(target.clone());
            self.visit(&target, depth.saturating_add(1));
        }
    }
}

/// Whether a bare Git directory (such as a repository under `~/.cargo/git/db`)
/// holds a remote URL with an embedded credential, includes external files, or
/// has an unreadable/incomplete config file (#1107).
pub fn bare_has_secret(git_dir: &Path) -> bool {
    let config_path = gitconfig::file(git_dir);
    let Ok(real) = std::fs::canonicalize(&config_path) else {
        return false;
    };
    let Ok(text) = text_of(&real) else {
        return true;
    };
    let config = gitconfig::read(&text);
    if !config.whole() {
        return true;
    }
    let mut found = Vec::new();
    secrets_in(&config, &mut found);
    !found.is_empty() || config.includes().next().is_some()
}

/// Add the remotes of `config` with an address that holds a secret.
fn secrets_in(config: &Config, found: &mut Vec<String>) {
    for (at, key, value) in config.variables() {
        let secret = matches!(key, "url" | "pushurl") && value.is_some_and(holds_secret);
        if let Some(name) = &at.sub
            && at.name == "remote"
            && secret
            && !found.contains(name)
        {
            found.push(name.clone());
        }
    }
}

/// `scheme://user:secret@host`, or a token in the user's place over HTTP.
fn holds_secret(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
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
        let mut found = Vec::new();
        secrets_in(&gitconfig::read(config), &mut found);
        assert_eq!(found, ["origin", "token"]);
    }

    #[test]
    fn included_files_the_sandbox_shows_are_read_once_and_within_bounds() -> TestResult {
        let (_held, dir) = scratch("includes")?;
        let main = dir.join("main");
        let write = |name: &str, text: &str| {
            std::fs::write(main.join(name), text).map_err(|e| e.to_string())
        };
        let secret = |name: &str| format!("[remote \"{name}\"]\n url = https://me:s@h/r\n");
        // One in the tree, one beside it where the sandbox has an empty
        // folder, one that is not there, and itself many times over.
        write("in", &secret("in"))?;
        std::fs::write(dir.join("out"), secret("out")).map_err(|e| e.to_string())?;
        let out = dir.join("out");
        let again = " path = config\n".repeat(300);
        let config = format!(
            "{}[include]\n path = ../in\n path = {}\n path = ../missing\n{again}",
            secret("own"),
            out.display()
        );
        write(".git/config", &config)?;
        let found = remotes_with_a_secret(&main);
        assert_eq!(found.remotes, ["own", "in"]);
        assert!(!found.partly, "{found:?}");
        std::fs::create_dir(main.join("folder")).map_err(|e| e.to_string())?;
        write(
            ".git/config",
            "[include]\n path = ../folder\n path = ../in\n",
        )?;
        let found = remotes_with_a_secret(&main);
        assert_eq!((found.remotes, found.partly), (vec!["in".to_owned()], true));
        let many: String = (0..40).map(|n| format!(" path = ../f{n}\n")).collect();
        (0..40).try_for_each(|n| write(&format!("f{n}"), ""))?;
        write(".git/config", &format!("[include]\n{many}"))?;
        assert!(remotes_with_a_secret(&main).partly);
        Ok(())
    }

    #[test]
    fn a_work_tree_named_in_a_file_git_refuses_is_not_believed() -> TestResult {
        let (_held, dir) = scratch("refused")?;
        std::fs::create_dir(dir.join("outer")).map_err(|e| e.to_string())?;
        let outer = dir.join("outer");
        git(&outer, &["init", "-q"])?;
        git(&outer, &["submodule", "--quiet", "add", "../main", "inner"])?;
        let config = outer.join(".git/modules/inner/config");
        let mut text = std::fs::read_to_string(&config).map_err(|e| e.to_string())?;
        text.push_str("[open\n");
        std::fs::write(&config, text).map_err(|e| e.to_string())?;
        assert_eq!(outside(&outer.join("inner")), Vec::<PathBuf>::new());
        Ok(())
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

    #[test]
    fn bare_has_secret_detects_remote_tokens_and_includes() -> TestResult {
        let held = Dir::new("gitdir-bare-secret").map_err(|e| e.to_string())?;
        let dir = std::fs::canonicalize(&held).map_err(|e| e.to_string())?;
        let clean = dir.join("clean");
        std::fs::create_dir_all(&clean).map_err(|e| e.to_string())?;
        std::fs::write(
            clean.join("config"),
            "[remote \"origin\"]\n\turl = https://github.com/org/repo.git\n",
        )
        .map_err(|e| e.to_string())?;
        assert!(!bare_has_secret(&clean));

        let with_pw = dir.join("with_pw");
        std::fs::create_dir_all(&with_pw).map_err(|e| e.to_string())?;
        std::fs::write(
            with_pw.join("config"),
            "[remote \"origin\"]\n\turl = https://user:secret-tok@github.com/org/repo.git\n",
        )
        .map_err(|e| e.to_string())?;
        assert!(bare_has_secret(&with_pw));

        let with_inc = dir.join("with_inc");
        std::fs::create_dir_all(&with_inc).map_err(|e| e.to_string())?;
        std::fs::write(with_inc.join("config"), "[include]\n\tpath = ../other\n")
            .map_err(|e| e.to_string())?;
        assert!(bare_has_secret(&with_inc));
        Ok(())
    }
}
