//! Whether Git's stored file data is stale for a whole work tree (#1475).
//! A copy or a restore keeps each file's bytes and modification time and
//! changes its inode and change time, so Git trusts nothing it stored and
//! compares the content of every file in every status that may not write
//! its index. A few entries of the index say so, and no content is read.
use super::kb::{KbRepository, read};
use super::start::{self, Does, Programs};
use super::{GitBudgets, GitError, GitExecutable};
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::time::Duration;

/// The longest a refresh is waited for.
const WAIT: Duration = Duration::from_secs(2);

/// Which of the stored data that a copy changes Git compares.
#[derive(Clone, Copy)]
struct Compared {
    inode: bool,
    change_time: bool,
}

impl Compared {
    /// As `core.checkStat` and `core.trustctime` have it; `get` asks Git
    /// for one setting.
    fn of(get: impl Fn(&[&str]) -> Option<Vec<u8>>) -> Self {
        let said = |args: &[&str]| {
            let out = get(args).unwrap_or_default();
            String::from_utf8_lossy(&out).trim().to_ascii_lowercase()
        };
        let minimal = said(&["--get", "core.checkStat"]) == "minimal";
        let trusted = said(&["--type=bool", "--get", "core.trustctime"]) != "false";
        Compared {
            inode: !minimal,
            change_time: !minimal && trusted,
        }
    }
}

/// The most entries that are compared.
const SAMPLE: usize = 16;

/// What the index stored of one file, as far as it is compared.
struct Stored<'a> {
    path: &'a str,
    /// Git keeps the low 32 bits of each.
    changed: u32,
    modified: u32,
    inode: u32,
    size: u32,
}

/// The entries of `ls-files --debug -z`: a path ends in NUL, and the lines
/// of its stored data stand before the next one.
fn entries(listing: &[u8]) -> Vec<Stored<'_>> {
    let mut parts = listing.split(|byte| *byte == 0);
    let mut path = parts.next().and_then(|one| std::str::from_utf8(one).ok());
    let mut out = Vec::new();
    for part in parts {
        let mut data = part.splitn(6, |byte| *byte == b'\n');
        let mut line = || {
            let line = data.next().unwrap_or_default();
            std::str::from_utf8(line).unwrap_or_default().trim()
        };
        let (changed, modified, device, _user, size) = (line(), line(), line(), line(), line());
        let after = |text: &str, label: &str| {
            let rest = text.split_once(label)?.1.trim_start();
            let digits = rest.split(|c: char| !c.is_ascii_digit()).next()?;
            digits.parse::<u32>().ok()
        };
        let stored = (|| {
            Some(Stored {
                path: path?,
                changed: after(changed, "ctime:")?,
                modified: after(modified, "mtime:")?,
                inode: after(device, "ino:")?,
                size: after(size, "size:")?,
            })
        })();
        out.extend(stored);
        path = (data.next()).and_then(|next| std::str::from_utf8(next).ok());
    }
    out
}

fn low(number: impl TryInto<u64>) -> u32 {
    let number: u64 = number.try_into().unwrap_or_default();
    u32::try_from(number & u64::from(u32::MAX)).unwrap_or_default()
}

/// Whether the stored data of the files `listing` names, under `top`, is
/// stale as a whole: every sampled file that still has its size and
/// modification time has another inode or change time, and they are at
/// least half of the sample. A file that was edited or touched is not
/// compared, so a tree that was worked in is never said to be stale.
fn looks_stale_stored<'a>(entries: &[Stored<'a>], top: &Path, by: Compared) -> bool {
    let step = entries.len().div_ceil(SAMPLE).max(1);
    let (mut sampled, mut compared, mut differ) = (0_usize, 0_usize, 0_usize);
    for stored in entries.iter().step_by(step) {
        let now = std::fs::symlink_metadata(top.join(stored.path));
        // A directory is a submodule's entry, which holds no file's data.
        if now.as_ref().is_ok_and(std::fs::Metadata::is_dir) {
            continue;
        }
        sampled = sampled.saturating_add(1);
        let Ok(now) = now else {
            continue;
        };
        if low(now.size()) != stored.size || low(now.mtime()) != stored.modified {
            continue;
        }
        compared = compared.saturating_add(1);
        if by.inode && low(now.ino()) != stored.inode
            || by.change_time && low(now.ctime()) != stored.changed
        {
            differ = differ.saturating_add(1);
        }
    }
    compared > 0 && differ == compared && compared.saturating_mul(2) >= sampled
}

fn looks_stale(listing: &[u8], top: &Path, by: Compared) -> bool {
    looks_stale_stored(&entries(listing), top, by)
}

const LISTING: [&str; 2] = ["--debug", "-z"];

/// [`looks_stale`] for the files under `pathspec` of the KB's repository.
/// Reads index stats in-process via `gix-index` (#1894), falling back to
/// `git ls-files --debug -z` when needed.
pub fn kb_index_stale(
    executable: &GitExecutable<'_>,
    repository: KbRepository<'_>,
    pathspec: &str,
    budgets: GitBudgets,
    cancelled: &AtomicBool,
) -> Result<bool, GitError> {
    let Some(top) = repository.work_tree else {
        return Ok(false);
    };
    // An unset setting is an exit code of its own: the default.
    let compared = Compared::of(|args| {
        let args = [&["config"], args].concat();
        read(executable, repository, &args, &[], budgets, cancelled).ok()
    });
    if let Some(stats) = super::gix_read::read_index_stats(repository.git_dir, pathspec)? {
        let stored: Vec<Stored<'_>> = stats
            .iter()
            .map(|s| Stored {
                path: &s.path,
                changed: s.changed,
                modified: s.modified,
                inode: s.inode,
                size: s.size,
            })
            .collect();
        return Ok(looks_stale_stored(&stored, top, compared));
    }
    let args = ["ls-files", LISTING[0], LISTING[1], "--", pathspec];
    let listing = read(executable, repository, &args, &[], budgets, cancelled)?;
    Ok(looks_stale(&listing, top, compared))
}

/// What became of [`refresh_stale`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refreshed {
    Nothing,
    Done,
    /// It took longer than [`WAIT`] and was left to finish by itself, so
    /// that Git still removes its lock.
    Left,
}

/// Whether the Git directory `git_dir` can be written by this process.
pub fn writable(git_dir: &Path) -> bool {
    rustix::fs::access(git_dir, rustix::fs::Access::WRITE_OK).is_ok()
}

/// Refresh the stored data of the repository found from each of `dirs`, once,
/// when it is stale as a whole: what any `git status` there does. Nothing is
/// done where its Git directory cannot be written or another Git holds the
/// index, and no lock is waited for.
pub fn refresh_stale(dirs: &[&Path]) -> Refreshed {
    let dirs: Vec<PathBuf> = dirs.iter().map(|dir| (*dir).to_owned()).collect();
    let done = within(WAIT, move || {
        let done = (dirs.iter()).map(|dir| refresh(dir) == Some(true));
        done.collect::<Vec<_>>().contains(&true)
    });
    match done {
        None => Refreshed::Left,
        Some(true) => Refreshed::Done,
        Some(false) => Refreshed::Nothing,
    }
}

/// What `work` came to, if it came within `wait`; it goes on otherwise.
fn within<T: Send + 'static>(
    wait: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (said, heard) = mpsc::sync_channel(1);
    if !crate::threads::try_spawn(move || {
        // Nobody listens any more once the wait is over.
        drop(said.send(work()));
    }) {
        return None;
    }
    heard.recv_timeout(wait).ok()
}

fn refresh(dir: &Path) -> Option<bool> {
    let out = |does, subcommand: &str, args: &[&str], at: &Path| {
        let mut git = start::operator(at, does, subcommand).ok()?;
        let done = git.args(args).output().ok()?;
        done.status.success().then_some(done.stdout)
    };
    let placed = ["--show-toplevel", "--absolute-git-dir"];
    let found = out(Does::Reads, "rev-parse", &placed, dir)?;
    let found = String::from_utf8(found).ok()?;
    let mut lines = found.lines().map(PathBuf::from);
    let (top, git_dir) = (lines.next()?, lines.next()?);
    if !writable(&git_dir) || git_dir.join("index.lock").exists() {
        return Some(false);
    }
    let tree = Does::Tree(Programs::Off);
    let listing = out(tree, "ls-files", &LISTING, &top)?;
    let compared = Compared::of(|args| out(Does::Reads, "config", args, &top));
    if !looks_stale(&listing, &top, compared) {
        return Some(false);
    }
    let does = Does::Refresh(Programs::Off);
    out(does, "update-index", &["-q", "--refresh"], &top).map(|_| true)
}

#[cfg(test)]
mod tests {
    use super::{Compared, Refreshed, looks_stale, refresh_stale, within};
    use crate::testdir::{self, Dir};
    use std::path::Path;
    use std::sync::mpsc;
    use std::time::Duration;

    type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    fn run(at: &Path, program: &str, args: &[&str]) -> TestResult<Vec<u8>> {
        let done = testdir::command(program)
            .args(args)
            .current_dir(at)
            .output()?;
        match done.status.success() {
            true => Ok(done.stdout),
            false => Err(format!("{program} {args:?} failed").into()),
        }
    }

    fn stale(top: &Path) -> TestResult<bool> {
        let listing = run(top, "git", &["ls-files", "--debug", "-z"])?;
        let all = Compared {
            inode: true,
            change_time: true,
        };
        Ok(looks_stale(&listing, top, all))
    }

    /// `name/tree`, committed, with `split` in a split index.
    fn repository(name: &str, split: bool) -> TestResult<Dir> {
        let dir = Dir::new(&format!("stale-{name}"))?;
        let tree = dir.join("tree");
        std::fs::create_dir_all(tree.join("sub"))?;
        run(&tree, "git", &["init", "-q"])?;
        for n in 0..40 {
            std::fs::write(tree.join(format!("sub/a file {n}")), format!("{n}\n"))?;
        }
        if split {
            run(&tree, "git", &["update-index", "--split-index"])?;
        }
        run(&tree, "git", &["add", "-A"])?;
        let commit = ["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm"];
        run(&tree, "git", &[&commit[..], &["one"]].concat())?;
        Ok(dir)
    }

    #[test]
    fn only_what_git_compares_makes_a_tree_stale() -> TestResult {
        let dir = repository("compared", false)?;
        let tree = dir.join("tree");
        run(&dir, "cp", &["-a", "tree", "copy"])?;
        let copy = dir.join("copy");
        run(&copy, "git", &["config", "core.checkStat", "minimal"])?;
        assert_eq!(refresh_stale(&[&copy]), Refreshed::Nothing, "minimal");
        // Only the change time moves.
        std::thread::sleep(Duration::from_millis(1100));
        run(&tree, "sh", &["-c", "chmod u+x sub/* && chmod u-x sub/*"])?;
        run(&tree, "git", &["config", "core.trustctime", "false"])?;
        assert_eq!(refresh_stale(&[&tree]), Refreshed::Nothing, "trustctime");
        run(&tree, "git", &["config", "core.trustctime", "true"])?;
        assert_eq!(refresh_stale(&[&tree]), Refreshed::Done);
        Ok(())
    }

    #[test]
    fn work_that_takes_too_long_is_left_to_finish() {
        let (go, waited) = mpsc::channel::<()>();
        let (done, finished) = mpsc::channel();
        let slow = within(Duration::from_millis(10), move || {
            let went = waited.recv();
            done.send(went.is_ok())
        });
        assert!(slow.is_none());
        assert_eq!(go.send(()), Ok(()));
        assert_eq!(finished.recv_timeout(Duration::from_secs(10)), Ok(true));
        assert_eq!(within(Duration::from_secs(10), || 1), Some(1));
    }

    #[test]
    fn a_copy_is_stale_and_a_tree_that_was_worked_in_is_not() -> TestResult {
        for split in [false, true] {
            let name = if split { "split" } else { "whole" };
            let dir = repository(name, split)?;
            let tree = dir.join("tree");
            assert!(!stale(&tree)?, "{name}: freshly committed");
            // One file put back by another program, its time kept.
            let back = "cp -p 'sub/a file 0' kept && mv kept 'sub/a file 0'";
            run(&tree, "sh", &["-c", back])?;
            assert!(!stale(&tree)?, "{name}: one file replaced");
            std::fs::write(tree.join("sub/a file 0"), "edited\n")?;
            run(&tree, "touch", &["sub/a file 1", "sub/a file 2"])?;
            assert!(!stale(&tree)?, "{name}: worked in");
            run(&tree, "sh", &["-c", "touch sub/*"])?;
            assert!(!stale(&tree)?, "{name}: all touched");
            run(&tree, "git", &["checkout", "-q", "--", "."])?;
            run(&dir, "cp", &["-a", "tree", "copy"])?;
            let copy = dir.join("copy");
            assert!(stale(&copy)?, "{name}: copied");
            std::fs::write(copy.join(".git/index.lock"), "")?;
            assert_eq!(
                refresh_stale(&[&copy]),
                Refreshed::Nothing,
                "{name}: another Git holds the index"
            );
            assert!(copy.join(".git/index.lock").exists() && stale(&copy)?);
            std::fs::remove_file(copy.join(".git/index.lock"))?;
            assert_eq!(refresh_stale(&[&copy]), Refreshed::Done, "{name}");
            assert!(!stale(&copy)?, "{name}: refreshed");
            assert_eq!(refresh_stale(&[&copy]), Refreshed::Nothing, "{name}: once");
        }
        Ok(())
    }
}
