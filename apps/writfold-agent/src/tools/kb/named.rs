//! The files a `kb` line names (#1713): each is read, and asked for where
//! it lies, as `read` asks for it.
use super::{Kb, line, words};
use std::path::PathBuf;
use writfold_harness::id::AgentId;
use writfold_kb::Named;

impl Kb {
    /// The files the line of an agent's call names, from its folder.
    pub(crate) fn named(&self, agent: AgentId, subject: &str) -> Vec<PathBuf> {
        let Ok(cwd) = self.trees.root(agent, &self.cwd) else {
            return Vec::new();
        };
        let Ok(words) = words(subject) else {
            return Vec::new();
        };
        match line::judged(&words, cwd.clone()) {
            Ok(line::Line::Flow { check, .. }) => check.into_iter().collect(),
            Ok(line::Line::Core { request, .. }) => {
                let named = request.verb.offer().named;
                (named.into_iter())
                    .filter_map(|one| match one {
                        Named::File(file) => Some(cwd.join(file)),
                        // Where Core will look; a repository it cannot
                        // place, it refuses.
                        Named::Cited { repo, path } => {
                            let kb = writfold_kb::workspace::discover(Some(&self.kb), &cwd).ok()?;
                            let top = writfold_kb::write::cite::located(&kb, repo, &cwd)?;
                            Some(top.join(path.trim_start_matches("./")))
                        }
                    })
                    .collect()
            }
            Err(_) => Vec::new(),
        }
    }
}
