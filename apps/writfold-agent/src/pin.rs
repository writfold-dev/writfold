//! The policy identity pinned at session start (#483): the digest of every
//! file under the policy directories Core reads at a harness site. Reading
//! and hashing them is IO and stays tested-only; what a moved or unreadable
//! pin means is the proved `native::policy::judge` (`pin_moved_denies`).
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use writfold_core::guard::Fact;
use writfold_kb::gate::places::digest_file;

/// The deepest directory level read under a policy root.
const DEPTH: usize = 8;

/// The digests of the policy files as they were when the session started.
#[derive(Debug)]
pub struct Pin {
    roots: Vec<PathBuf>,
    files: BTreeMap<PathBuf, String>,
}

/// What a check found.
#[derive(Debug, Eq, PartialEq)]
pub struct Checked {
    pub fact: Fact,
    /// The first file that differs, or why the files could not be read.
    pub why: Option<String>,
}

impl Pin {
    /// Pin the files under `roots` (a root that does not exist pins no
    /// files; one created later is a change).
    pub fn take(roots: Vec<PathBuf>) -> Result<Self, String> {
        let files = scan(&roots)?;
        Ok(Pin { roots, files })
    }

    /// How many files the pin holds.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.files.len()
    }

    /// The files as they are now, against the pin.
    pub fn check(&self) -> Checked {
        let now = match scan(&self.roots) {
            Ok(now) => now,
            Err(why) => {
                return Checked {
                    fact: Fact::Unknown,
                    why: Some(why),
                };
            }
        };
        let changed = self
            .files
            .iter()
            .find(|(path, digest)| now.get(*path) != Some(*digest))
            .map(|(path, _)| format!("{} changed or was removed", path.display()))
            .or_else(|| {
                now.keys()
                    .find(|path| !self.files.contains_key(*path))
                    .map(|path| format!("{} was added", path.display()))
            });
        Checked {
            fact: if changed.is_some() {
                Fact::Unmet
            } else {
                Fact::Met
            },
            why: changed,
        }
    }
}

fn scan(roots: &[PathBuf]) -> Result<BTreeMap<PathBuf, String>, String> {
    let mut out = BTreeMap::new();
    for root in roots {
        if root.exists() {
            walk(root, 0, &mut out)?;
        }
    }
    Ok(out)
}

fn walk(dir: &Path, depth: usize, out: &mut BTreeMap<PathBuf, String>) -> Result<(), String> {
    if depth > DEPTH {
        return Err(format!("{} is nested too deep to pin", dir.display()));
    }
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
        if path.is_dir() {
            walk(&path, depth + 1, out)?;
        } else {
            let digest = digest_file(&path)?;
            out.insert(path, digest);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> Result<PathBuf, String> {
        let at = std::env::temp_dir().join(format!("writfold-pin-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(at.join("guards")).map_err(|e| e.to_string())?;
        std::fs::write(at.join("guards/a.toml"), "x").map_err(|e| e.to_string())?;
        Ok(at)
    }

    #[test]
    fn an_unchanged_policy_is_met_and_any_change_is_named() -> Result<(), String> {
        let at = dir("change")?;
        let pin = Pin::take(vec![at.clone()])?;
        assert_eq!(pin.check().fact, Fact::Met);
        std::fs::write(at.join("guards/a.toml"), "y").map_err(|e| e.to_string())?;
        let moved = pin.check();
        assert_eq!(moved.fact, Fact::Unmet);
        assert!(moved.why.is_some_and(|w| w.contains("a.toml changed")));
        std::fs::write(at.join("guards/a.toml"), "x").map_err(|e| e.to_string())?;
        std::fs::write(at.join("guards/b.toml"), "x").map_err(|e| e.to_string())?;
        assert!(
            pin.check()
                .why
                .is_some_and(|w| w.contains("b.toml was added"))
        );
        Ok(())
    }

    #[test]
    fn a_policy_directory_created_later_is_a_change() -> Result<(), String> {
        let at = std::env::temp_dir().join(format!("writfold-pin-{}-late", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        let pin = Pin::take(vec![at.clone()])?;
        assert_eq!(pin.len(), 0);
        std::fs::create_dir_all(&at).map_err(|e| e.to_string())?;
        std::fs::write(at.join("guards.toml"), "posture = \"open\"").map_err(|e| e.to_string())?;
        assert_eq!(pin.check().fact, Fact::Unmet);
        Ok(())
    }

    /// A profile is a file under `.writfold/agents/`: editing one mid-session
    /// moves the pin like any other policy file (#531).
    #[test]
    fn editing_a_profile_mid_session_is_a_change_the_pin_names() -> Result<(), String> {
        let at = std::env::temp_dir().join(format!("writfold-pin-{}-agents", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        let agents = at.join(".writfold/agents");
        std::fs::create_dir_all(&agents).map_err(|e| e.to_string())?;
        std::fs::write(agents.join("reviewer.toml"), "tools = []").map_err(|e| e.to_string())?;
        let pin = Pin::take(vec![at.join(".writfold")])?;
        assert_eq!(pin.check().fact, Fact::Met);
        std::fs::write(agents.join("reviewer.toml"), "tools = [\"shell\"]")
            .map_err(|e| e.to_string())?;
        let moved = pin.check();
        assert_eq!(moved.fact, Fact::Unmet);
        assert!(
            moved
                .why
                .is_some_and(|w| w.contains("reviewer.toml changed"))
        );
        Ok(())
    }
}
