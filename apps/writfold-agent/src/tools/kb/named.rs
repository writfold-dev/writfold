//! The files a `kb` line names (#1713): each is read, and asked for where
//! it lies, as `read` asks for it.
use super::{Kb, line};
use std::path::PathBuf;
use writfold_kb::Named;

impl Kb {
    /// The files a line that was read names, from `cwd`.
    pub(super) fn named(&self, line: &line::Line, cwd: &std::path::Path) -> Vec<PathBuf> {
        let request = match line {
            line::Line::Flow { check, .. } => return check.iter().cloned().collect(),
            line::Line::Core { request, .. } => request,
        };
        let named = request.verb.offer().named;
        (named.into_iter())
            .filter_map(|one| match one {
                Named::File(file) => Some(cwd.join(file)),
                // Where Core will look; a repository it cannot place, it
                // refuses.
                Named::Cited { repo, path } => {
                    let kb = writfold_kb::workspace::discover(Some(&self.kb), cwd).ok()?;
                    let top = writfold_kb::write::cite::located(&kb, repo, cwd)?;
                    Some(top.join(path.trim_start_matches("./")))
                }
            })
            .collect()
    }
}
