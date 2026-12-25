//! What one `cat-file --batch-check` answers about a repository before the
//! questions are asked (#1212): the commits its remotes, `HEAD`, the map's
//! `ref=` and the citations name, and what each cited path holds there. A
//! question the batch did not cover is asked on its own, and a batch that
//! fails (a partial clone lacks an object, a corrupt one) answers nothing, so
//! every question is then asked on its own as before and its failure is its
//! own.
use crate::error::Result;
use crate::workspace::{CANCELLED, budgets};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::Ordering;
use writfold_domain::GitObjectId;
use writfold_runtime::git::start::Programs;
use writfold_runtime::git::{GitExecutable, KbRepository, kb_batch_check, kb_commit};

/// One answer of `--batch-check`: the object and its type, or missing.
pub(super) type Answer = Option<(GitObjectId, String)>;

/// The answers known ahead, by the name asked.
pub(crate) struct Ahead {
    /// Whether questions are put together at all. Without it every question
    /// is one process, which is what the tests compare against.
    pub(super) together: bool,
    known: HashMap<String, Answer>,
}

impl Ahead {
    /// Nothing known ahead; `together` still lets later questions be
    /// batched.
    pub(super) fn none(together: bool) -> Self {
        Self {
            together,
            known: HashMap::new(),
        }
    }

    /// Ask `names` in one process. A name holding a line break is left out.
    pub(super) fn ask(git: &GitExecutable<'_>, git_dir: &Path, names: Vec<String>) -> Self {
        let mut seen = HashSet::new();
        let names: Vec<String> = names
            .into_iter()
            .filter(|name| !name.contains('\n') && seen.insert(name.clone()))
            .collect();
        let mut ahead = Self::none(true);
        if names.is_empty() || CANCELLED.load(Ordering::Relaxed) {
            return ahead;
        }
        let answers = budgets().ok().and_then(|budgets| {
            kb_batch_check(git, reads(git_dir), &names, budgets, &CANCELLED).ok()
        });
        if let Some(answers) = answers {
            ahead.known = names.into_iter().zip(answers).collect();
        }
        ahead
    }

    /// The full commit `spec` names, or `None` when it names none.
    pub(super) fn commit(
        &self,
        git: &GitExecutable<'_>,
        git_dir: &Path,
        spec: &str,
    ) -> Result<Option<GitObjectId>> {
        match self.known.get(&peeled(spec)) {
            Some(Some((id, kind))) if kind == "commit" => return Ok(Some(id.clone())),
            Some(None) => return Ok(None),
            _ => {}
        }
        Ok(kb_commit(
            git,
            reads(git_dir),
            spec,
            budgets()?,
            &CANCELLED,
        )?)
    }

    /// What `spec:path` holds, told of the commit `target` that `spec` names.
    pub(super) fn alias(&mut self, target: &GitObjectId, specs: &[String], paths: &[&str]) {
        for spec in specs {
            let at = self.known.get(&peeled(spec)).and_then(Option::as_ref);
            if at.is_none_or(|(id, _)| id != target) {
                continue;
            }
            for path in paths {
                if let Some(answer) = self.known.get(&format!("{spec}:{path}")) {
                    let answer = answer.clone();
                    self.known
                        .insert(format!("{}:{path}", target.as_str()), answer);
                }
            }
        }
    }

    /// `--batch-check` answers for `names`: those not known are asked in one
    /// process.
    pub(super) fn check(
        &self,
        git: &GitExecutable<'_>,
        git_dir: &Path,
        names: &[String],
    ) -> Result<Vec<Answer>> {
        let unknown: Vec<String> = names
            .iter()
            .filter(|name| !self.known.contains_key(*name))
            .cloned()
            .collect();
        let mut found = if unknown.is_empty() {
            Vec::new()
        } else {
            kb_batch_check(git, reads(git_dir), &unknown, budgets()?, &CANCELLED)?
        }
        .into_iter();
        Ok(names
            .iter()
            .map(|name| match self.known.get(name) {
                Some(answer) => answer.clone(),
                None => found.next().flatten(),
            })
            .collect())
    }
}

/// The name that asks for the commit `spec` names.
pub(super) fn peeled(spec: &str) -> String {
    format!("{spec}^{{commit}}")
}

fn reads(git_dir: &Path) -> KbRepository<'_> {
    KbRepository {
        git_dir,
        work_tree: None,
        programs: Programs::Off,
    }
}
