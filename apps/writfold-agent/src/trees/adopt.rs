//! What a child's tree came to, applied to its parent's: once, onto a base
//! that did not move, and never merged.
use super::{Trees, git_at, read, said, short};
use std::path::Path;
use writfold_core::native::fleet::{self, Adopt};
use writfold_harness::id::AgentId;

impl Trees {
    /// Apply `agent`'s sealed commit to `main`, once, onto a base that is
    /// still an ancestor with no touched path changed since. The paths it
    /// changed, or why nothing was changed.
    pub fn take(&self, agent: AgentId, main: &Path) -> Result<Vec<String>, String> {
        let (base, head, sealed, path, done) = {
            let inner = self.lock();
            let kid = inner.kids.get(&agent).ok_or("it has no tree of its own")?;
            let sealed = kid.sealed.clone().ok_or("its tree is not sealed")?;
            (
                kid.base.clone(),
                kid.head.clone(),
                sealed,
                kid.path.clone(),
                inner.adopted.contains(&agent),
            )
        };
        let Some(commit) = sealed.commit else {
            if sealed.failed {
                return Err(said::commit_failed(&path));
            }
            return Err("it changed no file: there is nothing to adopt".into());
        };
        let ancestor = read(main, &["merge-base", "--is-ancestor", &head, "HEAD"]).is_ok();
        let clean = ancestor && self.unchanged_since(main, &base, &sealed.paths);
        match fleet::adopt(done, ancestor, clean) {
            Adopt::Apply => {}
            Adopt::Again => return Err("it was adopted already".into()),
            Adopt::BaseMoved => {
                return Err(format!(
                    "the commit your tree was on when it began ({}) is not an ancestor of your tree now; nothing was changed",
                    short(&head)
                ));
            }
            Adopt::Conflict => {
                return Err(
                    "a path it changed was changed in your tree since it began; nothing was changed; resolve it yourself, the harness never merges"
                        .into(),
                );
            }
        }
        let patch = git_at(&path, &["diff", "--binary", &base, &commit], false)?
            .output()
            .map_err(|why| why.to_string())?;
        let mut apply = git_at(main, &["apply", "--whitespace=nowarn"], true)?
            .stdin(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|why| why.to_string())?;
        if let Some(mut stdin) = apply.stdin.take() {
            use std::io::Write;
            stdin
                .write_all(&patch.stdout)
                .map_err(|why| why.to_string())?;
        }
        let done = apply.wait_with_output().map_err(|why| why.to_string())?;
        if !done.status.success() {
            return Err(format!(
                "the patch did not apply; nothing was changed: {}",
                String::from_utf8_lossy(&done.stderr).trim()
            ));
        }
        self.lock().adopted.insert(agent);
        self.forget(agent);
        Ok(sealed.paths)
    }

    /// Whether no path of `paths` differs from `base` in `main`'s work
    /// tree as it is now, uncommitted changes and untracked files included
    /// (a file the base lacked must not exist there either).
    fn unchanged_since(&self, main: &Path, base: &str, paths: &[String]) -> bool {
        paths.iter().all(|path| {
            let there = main.join(path);
            match read(main, &["rev-parse", &format!("{base}:{path}")]) {
                Ok(blob) => {
                    there.is_file()
                        && read(main, &["hash-object", "--", path]).is_ok_and(|now| now == blob)
                }
                Err(_) => !there.exists(),
            }
        })
    }
}
