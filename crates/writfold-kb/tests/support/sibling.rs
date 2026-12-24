//! A repository with an index in its main work tree and a second work tree,
//! for the tests of the takeover (#1357).
use super::{TestResult, World, git, indexed, world};
use std::path::{Path, PathBuf};
use std::time::Duration;
use writfold_kb::Verb;
use writfold_kb::index::place::Place;
use writfold_kb::index::takeover::{self, Bounds};
use writfold_kb::index::{self, Opened};
use writfold_kb::workspace::{GitTool, Workspace, discover};

/// A repository whose main work tree has an index, and where a second
/// work tree will be.
pub struct Two {
    pub w: World,
    pub tree: PathBuf,
}

pub fn main_only() -> TestResult<Two> {
    let w = world(&[])?;
    indexed(&w)?;
    let tree = w.base.join("second");
    Ok(Two { w, tree })
}

impl Two {
    pub fn add(&self, at: &str) -> TestResult {
        let tree = self.tree.to_str().ok_or("a UTF-8 path")?;
        git(&self.w.kb, &["worktree", "add", "-q", "--detach", tree, at])?;
        Ok(())
    }

    pub fn run(&self, verb: Verb) -> TestResult<(String, u8)> {
        let mut request = self.w.request(verb);
        request.kb = Some(self.tree.clone());
        self.w.run(&request)
    }

    pub fn dir(&self) -> PathBuf {
        self.w.kb.join(".git/worktrees/second/writfold")
    }

    pub fn names(&self) -> Vec<String> {
        let mut found: Vec<String> = std::fs::read_dir(self.dir())
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        found.sort();
        found
    }

    pub fn leftovers(&self) -> Vec<String> {
        let mut names = self.names();
        names.retain(|n| n.ends_with(".tmp") || n.ends_with("-journal"));
        names
    }

    /// The first command takes the sibling's index over, derives `derived`
    /// files, says where it came from, and the result equals a rebuild.
    pub fn takes(&self, derived: usize) -> TestResult {
        let (text, exit) = self.run(Verb::IndexStatus)?;
        assert_eq!(exit, 0, "{text}");
        assert!(text.contains(&format!("[refreshed:{derived}]")), "{text}");
        let note = "the index was taken from the work tree at <WORLD>/kb";
        assert!(text.contains(note), "{text}");
        assert!(text.contains("taken-from: <WORLD>/kb"), "{text}");
        self.equal()?;
        // Said once.
        let (text, _) = self.run(Verb::IndexStatus)?;
        assert!(!text.contains(note), "{text}");
        Ok(())
    }

    pub fn builds(&self) -> TestResult {
        let (text, exit) = self.run(Verb::IndexStatus)?;
        assert_eq!(exit, 0, "{text}");
        assert!(text.contains("[rebuilt]"), "{text}");
        assert!(!text.contains("taken from"), "{text}");
        self.equal()
    }

    pub fn equal(&self) -> TestResult {
        let (text, exit) = self.run(Verb::IndexVerify)?;
        assert_eq!(exit, 0, "{text}");
        assert_eq!(self.leftovers(), Vec::<String>::new());
        Ok(())
    }

    pub fn workspace(&self) -> TestResult<Workspace> {
        Ok(discover(Some(&self.tree), &self.tree)?)
    }
}

pub fn append(root: &Path, path: &str, text: &str) -> TestResult {
    let file = root.join(path);
    let mut held = std::fs::read_to_string(&file)?;
    held.push_str(text);
    std::fs::write(file, held)?;
    Ok(())
}

pub fn commit(root: &Path, what: &str) -> TestResult {
    git(root, &["add", "-A"])?;
    git(root, &["commit", "-q", "-m", what])?;
    Ok(())
}

pub fn take_with(
    two: &Two,
    bounds: &Bounds<'_>,
    probe: &dyn Fn(&str),
) -> TestResult<Option<Opened>> {
    let ws = two.workspace()?;
    let repo = ws.repo.as_ref().ok_or("under Git")?;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let place = Place::of(repo)?;
    let snapshot = index::observe(&ws, repo, &git)?;
    Ok(takeover::take(
        (&ws, repo, &git),
        (&place, probe),
        &snapshot,
        bounds,
    )?)
}

pub fn bounds<'a>(free: &'a dyn Fn(&Path) -> std::io::Result<u64>) -> Bounds<'a> {
    Bounds {
        wait: Duration::from_millis(50),
        free,
        ..Bounds::command()
    }
}
