//! A walk of a repository, by the commands that move HEAD, the index and
//! the files apart: staging, taking out of the index, moving, marking to
//! be added, committing, taking commits back (which often leaves a merge
//! that is not settled), `reset --soft`, the two marks that hide a path
//! from `git status`, and sparse checkout. After every step the subject is
//! held against Git itself:
//!
//! - the digest of the work tree is the digest of the commit that would
//!   record it (`git add -A` into a new index, and a path sparse checkout
//!   left out as the index holds it), so committing the tree changes no
//!   digest;
//! - two states have one digest only if that commit's tree is the same,
//!   so any change a commit records changes the digest;
//! - what the look holds as HEAD's tree is `ls-tree -r HEAD`, path by path.
//!
//! The walk is the same every run. It found that the index cannot stand
//! for HEAD's tree (#1562). `WRITFOLD_GATE_WALK=40x250` walks 40 seeds of
//! 250 steps by hand, and `1x250@5` the fifth alone.
mod support;

use std::collections::BTreeMap;
use std::path::Path;
use support::{TestResult, World, git, world};
use writfold_kb::gate::subject::{Subject, at_commit, snapshot};

const NAMES: [&str; 8] = [
    "a.txt",
    "b.txt",
    "src/c.rs",
    "src/d.rs",
    "src/in/e.rs",
    "bin/run",
    "docs/f.md",
    "g",
];

/// A small repeatable source of numbers.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = (self.0)
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from((self.0 >> 33) % (sides as u64)).unwrap_or(0)
    }
}

/// One step of the walk. A command Git refuses in the state it meets is a
/// step that changed nothing.
fn step(code: &Path, dice: &mut Dice, at: usize) {
    use std::os::unix::fs::PermissionsExt as _;
    let name = NAMES[dice.roll(NAMES.len())];
    let other = NAMES[dice.roll(NAMES.len())];
    let file = code.join(name);
    let made = |text: String| {
        let folder = file.parent().map(std::fs::create_dir_all);
        folder.is_some_and(|made| made.is_ok()) && std::fs::write(&file, text).is_ok()
    };
    let told = |args: &[&str]| git(code, args).is_ok();
    let even = at.is_multiple_of(2);
    let _done: bool = match dice.roll(31) {
        0..=4 => made(format!("{name} at step {at}\n")),
        5 => made(String::new()),
        6 => std::fs::remove_file(&file).is_ok(),
        7 => {
            let mode = std::fs::Permissions::from_mode(if even { 0o755 } else { 0o644 });
            std::fs::set_permissions(&file, mode).is_ok()
        }
        8 => {
            std::fs::remove_file(&file).is_ok()
                && std::os::unix::fs::symlink(format!("to-{at}"), &file).is_ok()
        }
        9 | 10 => told(&["add", "--sparse", "--", name]),
        11 => told(&["add", "-A"]),
        12 | 13 => told(&["add", "-N", "--", name]),
        14 => told(&["rm", "-q", "--cached", "--sparse", "--", name]),
        15 => told(&["mv", "-f", name, other]),
        16 | 17 => told(&["commit", "-q", "-m", "a step"]),
        18 => told(&["commit", "-q", "-a", "-m", "a step, all"]),
        19 => told(&["reset", "-q"]),
        20 => told(&["reset", "-q", "--soft", "HEAD~1"]),
        // A commit taken back or brought again: often it does not apply,
        // and the index holds the stages of a merge that is not settled.
        21..=23 => {
            let back = format!("HEAD~{}", 1 + dice.roll(4));
            let verb = if even { "revert" } else { "cherry-pick" };
            told(&[verb, "--no-edit", "--allow-empty", &back])
        }
        24..=27 => {
            let marks = [
                "--assume-unchanged",
                "--skip-worktree",
                "--assume-unchanged",
                "--skip-worktree",
                "--no-assume-unchanged",
                "--no-skip-worktree",
            ];
            told(&["update-index", marks[dice.roll(6)], "--", name])
        }
        // Sparse checkout leaves a folder out, or is switched off again.
        28 => {
            let out = ["!/src/", "!/docs/"][dice.roll(2)];
            told(&["sparse-checkout", "set", "--no-cone", "/*", out])
        }
        _ => told(&["sparse-checkout", "disable"]),
    };
}

/// Git with `index` as its index.
fn git_at(code: &Path, index: &Path, args: &[&str]) -> TestResult<String> {
    let mut command = writfold_runtime::testdir::command("git");
    let output = command
        .current_dir(code)
        .env("GIT_INDEX_FILE", index)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args(["-c", "user.name=Fixture"])
        .args(["-c", "user.email=fixture@example.invalid"])
        .args(args)
        .output()?;
    if !output.status.success() {
        return Err(format!("git {args:?}: {}", String::from_utf8_lossy(&output.stderr)).into());
    }
    Ok(String::from_utf8(output.stdout)?.trim_end().to_owned())
}

/// The commit that would record the work tree, made by Git: every file
/// added into a new index, so that no mark and no remembered time stands
/// between a file and its bytes. A copy of the repository's index will not
/// do: the copy is newer than the entries in it, so Git trusts the
/// remembered size and time of a file that was changed in the same moment
/// as the index and never reads it, where `git status` on the index itself
/// reads it. The walk met that within a hundred steps. A path left alone with no file is taken
/// as the index holds it, which is what `git commit` records for one
/// sparse checkout left out; one only marked to be added is in no commit.
fn recorded(w: &World) -> TestResult<(String, String)> {
    let index = w.base.join("walk-index");
    if index.exists() {
        std::fs::remove_file(&index)?;
    }
    git_at(&w.code, &index, &["add", "-A", "--sparse"])?;
    let in_head = git(&w.code, &["ls-tree", "-r", "--name-only", "HEAD"])?;
    let staged = git(
        &w.code,
        &["diff", "--cached", "--name-only", "--no-renames"],
    )?;
    for line in git(&w.code, &["ls-files", "-s", "-v"])?.lines() {
        let (meta, path) = line.split_once('\t').ok_or("ls-files line")?;
        let fields: Vec<&str> = meta.split(' ').collect();
        let left_out = fields[0].eq_ignore_ascii_case("s")
            && fields[3] == "0"
            && w.code.join(path).symlink_metadata().is_err();
        // Git shows a path only marked to be added in neither list.
        if left_out
            && in_head
                .lines()
                .chain(staged.lines())
                .any(|known| known == path)
        {
            let entry = format!("{},{},{path}", fields[1], fields[2]);
            git_at(
                &w.code,
                &index,
                &["update-index", "--add", "--cacheinfo", &entry],
            )?;
        }
    }
    let tree = git_at(&w.code, &index, &["write-tree"])?;
    let commit = git_at(
        &w.code,
        &index,
        &["commit-tree", "-m", "the work tree", &tree],
    )?;
    Ok((tree, commit))
}

/// What the walk met, for the count at its end.
#[derive(Default)]
struct Met {
    staged: usize,
    unmerged: usize,
    hidden: usize,
    left_out: usize,
    /// The digest of each tree a commit would record, and the other way.
    digests: BTreeMap<String, String>,
    trees: BTreeMap<String, String>,
}

fn walk(seed: u64, steps: usize, met: &mut Met) -> TestResult {
    let w = world(&[])?;
    let tool = writfold_kb::workspace::GitTool::locate()?;
    let executable = tool.admit()?;
    let subject = Subject {
        top: w.code.clone(),
        git_dir: w.code.join(".git"),
        name: "demo-service".into(),
        kb_runs_prefix: None,
    };
    let mut dice = Dice(seed);
    for at in 0..steps {
        step(&w.code, &mut dice, at);
        let state = |what: &str| -> TestResult<String> {
            let status = git(&w.code, &["status", "--porcelain=v2"])?;
            let index = git(&w.code, &["ls-files", "-s", "-v"])?;
            let head = git(&w.code, &["ls-tree", "-r", "HEAD"])?;
            Ok(format!(
                "seed {seed}, step {at}: {what}\nstatus:\n{status}\nindex:\n{index}\nHEAD:\n{head}"
            ))
        };
        let looked = snapshot(&executable, &subject, &|_| true)?;
        // HEAD's tree as the look holds it.
        let head = git(&w.code, &["ls-tree", "-r", "HEAD"])?;
        let mut at_head = BTreeMap::new();
        for line in head.lines() {
            let (meta, path) = line.split_once('\t').ok_or("ls-tree line")?;
            at_head.insert(path, meta.rsplit(' ').next());
        }
        for name in NAMES {
            if looked.committed(name) != at_head.get(name).copied().flatten() {
                return Err(state(&format!("{name} is not held as HEAD has it"))?.into());
            }
        }
        // The digest of the work tree is that of the commit recording it.
        let (tree, commit) = recorded(&w)?;
        let commit = writfold_domain::GitObjectId::new(looked.commit.format(), commit)?;
        let listed = at_commit(&executable, &subject, commit)?;
        let (ours, gits) = (looked.scoped(&["**"]), listed.scoped(&["**"]));
        if (ours.digest.as_str(), ours.paths) != (gits.digest.as_str(), gits.paths) {
            let recorded = git(&w.code, &["ls-tree", "-r", &tree])?;
            let dirty = looked.dirty();
            let what = format!(
                "the digest is not of the tree a commit records:\n{recorded}\ndirty: {dirty:?}"
            );
            return Err(state(&what)?.into());
        }
        // One digest, one tree.
        let digest = met
            .digests
            .entry(tree.clone())
            .or_insert(ours.digest.clone());
        let known = met.trees.entry(ours.digest.clone()).or_insert(tree.clone());
        if (digest.as_str(), known.as_str()) != (ours.digest.as_str(), tree.as_str()) {
            return Err(state("two trees with one digest, or one with two")?.into());
        }
        let index = git(&w.code, &["ls-files", "-s", "-v"])?;
        met.staged += usize::from(!git(&w.code, &["diff", "--cached", "--name-only"])?.is_empty());
        met.unmerged += usize::from(index.lines().any(|line| !line.contains(" 0\t")));
        met.hidden += usize::from(looked.hides(&["**"]));
        met.left_out += usize::from(index.lines().any(|line| {
            let path = line.split_once('\t').map_or("", |(_, path)| path);
            line.starts_with(['S', 's']) && w.code.join(path).symlink_metadata().is_err()
        }));
    }
    Ok(())
}

#[test]
fn through_a_walk_the_digest_is_of_the_tree_a_commit_would_record() -> TestResult {
    let asked = std::env::var("WRITFOLD_GATE_WALK").unwrap_or_else(|_| "3x120".to_owned());
    let (seeds, steps) = asked
        .split_once('x')
        .ok_or("WRITFOLD_GATE_WALK=<seeds>x<steps>")?;
    let (steps, first) = steps.split_once('@').unwrap_or((steps, "1"));
    let (seeds, steps, first): (u64, usize, u64) = (seeds.parse()?, steps.parse()?, first.parse()?);
    let mut met = Met::default();
    for seed in first..first + seeds {
        walk(seed, steps, &mut met)?;
    }
    let trees = met.digests.len();
    let counts = format!(
        "{trees} trees; staged {}, unmerged {}, hidden {}, left out {}",
        met.staged, met.unmerged, met.hidden, met.left_out
    );
    eprintln!("the walk met {counts}");
    // The walk is worth its name only where it met these states.
    let enough = usize::try_from(seeds)? * steps / 40;
    assert!(trees > enough * 4, "{counts}");
    assert!(
        met.staged > enough && met.unmerged > 0 && met.hidden > enough && met.left_out > 0,
        "{counts}"
    );
    Ok(())
}
