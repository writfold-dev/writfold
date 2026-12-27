//! The steps that touch what is shared: the entries into the index, the
//! branch to the commit, and both taken back where it cannot be made.
use super::message::Plan;
use super::note::{self, Note, Noted};
use super::steps::{Built, Commits, Operator, Stop};
use super::{Step, said};
use writfold_runtime::git::{
    KbAs, KbLook, kb_fast_import, kb_hash_paths, kb_index_add, kb_index_set, kb_look,
    kb_ref_transaction,
};

impl Commits<'_> {
    pub(super) fn publish(
        &self,
        with: KbAs<'_>,
        operator: &Operator,
        plan: &Plan<'_>,
        look: &KbLook,
    ) -> Result<Built, Stop> {
        let tip = look.head.as_ref().map(|id| id.as_str());
        let commit = kb_fast_import(with, &plan.stream(operator, tip))?;
        (self.probe)(Step::Built);
        let paths: Vec<String> = plan.files.iter().map(|(path, ..)| path.clone()).collect();
        // A Git of the person's holds the index for a moment: once more.
        if kb_index_add(with, &paths).is_err() {
            std::thread::sleep(std::time::Duration::from_millis(100));
            kb_index_add(with, &paths)?;
        }
        (self.probe)(Step::Indexed);
        let none = "0".repeat(commit.as_str().len());
        let moves = format!(
            "update HEAD {} {}\ndelete refs/writfold/pending/{}\n",
            commit.as_str(),
            tip.unwrap_or(&none),
            plan.note.id
        );
        let why = format!("commit: {}", plan.subject());
        if kb_ref_transaction(with, &why, &moves).is_err() {
            return Ok(Built::Moved);
        }
        (self.probe)(Step::Committed);
        Ok(Built::Done(Some(self.landed(
            with,
            plan,
            commit.as_str(),
        )?)))
    }

    /// What is said of a commit that stands, and what is kept of it.
    fn landed(&self, with: KbAs<'_>, plan: &Plan<'_>, commit: &str) -> Result<String, Stop> {
        if plan.part.is_some() {
            let line = format!("{} is a part: {}", said::short(commit), plan.subject());
            said::record(self.state, "parts", &plan.note.id, &line)?;
        }
        if note::branch(self.repo).is_some() {
            return Ok(said::committed(commit, &plan.subject()));
        }
        // HEAD was detached after the look: no branch moved.
        let line = said::kept(commit, &plan.note.id);
        let keep = format!("create refs/writfold/kept/{} {commit}\n", plan.note.id);
        kb_ref_transaction(with, "writfold: kept", &keep)?;
        said::record(self.state, "kept", &plan.note.id, &line)?;
        Ok(line)
    }

    /// Take out of the shared index what is still ours there, and the
    /// pending ref.
    pub(super) fn give_up(
        &self,
        with: KbAs<'_>,
        note: &Note,
        there: &[&Noted],
    ) -> Result<(), Stop> {
        let paths: Vec<String> = there.iter().map(|one| one.path.clone()).collect();
        let look = kb_look(with, &paths, None)?;
        let blobs = kb_hash_paths(with, &paths)?;
        let mut back = Vec::new();
        for (path, blob) in paths.iter().zip(&blobs) {
            let ours = (look.entries.iter()).find(|e| {
                e.path == *path && !e.untracked && e.staged != '.' && e.index.as_ref() == Some(blob)
            });
            let Some(entry) = ours else { continue };
            let none = "0".repeat(blob.as_str().len());
            back.push(match &entry.head {
                Some(head) => (entry.head_mode, head.as_str().to_owned(), path.clone()),
                None => (0, none, path.clone()),
            });
        }
        if !back.is_empty() {
            kb_index_set(with, &back)?;
        }
        let gone = format!("delete refs/writfold/pending/{}\n", note.id);
        kb_ref_transaction(with, "writfold: given up", &gone)?;
        Ok(())
    }
}
