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
        let none = "0".repeat(commit.as_str().len());
        let added: Vec<String> = plan
            .files
            .iter()
            .filter(|(_, _, mode)| *mode != 0)
            .map(|(path, ..)| path.clone())
            .collect();
        let removed: Vec<(u32, String, String)> = plan
            .files
            .iter()
            .filter(|(_, _, mode)| *mode == 0)
            .map(|(path, ..)| (0, none.clone(), path.clone()))
            .collect();
        // A Git of the person's holds the index for a moment: once more.
        if !added.is_empty() && kb_index_add(with, &added).is_err() {
            std::thread::sleep(std::time::Duration::from_millis(100));
            kb_index_add(with, &added)?;
        }
        if !removed.is_empty() && kb_index_set(with, &removed).is_err() {
            std::thread::sleep(std::time::Duration::from_millis(100));
            kb_index_set(with, &removed)?;
        }
        (self.probe)(Step::Indexed);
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
        let hash_paths: Vec<String> = there
            .iter()
            .filter(|one| one.bytes.is_some())
            .map(|one| one.path.clone())
            .collect();
        let hashed = match hash_paths.is_empty() {
            true => Vec::new(),
            false => kb_hash_paths(with, &hash_paths)?,
        };
        let mut hashed = hashed.into_iter();
        let mut back = Vec::new();
        for file in there {
            let blob = file.bytes.as_ref().and_then(|_| hashed.next());
            let ours = (look.entries.iter()).find(|e| {
                if e.path != file.path || e.untracked {
                    return false;
                }
                match &blob {
                    Some(b) => e.staged != '.' && e.index.as_ref() == Some(b),
                    None => e.staged == 'D',
                }
            });
            let Some(entry) = ours else { continue };
            let len = entry.head.as_ref().map_or(40, |h| h.as_str().len());
            let none = "0".repeat(len);
            back.push(match &entry.head {
                Some(head) => (entry.head_mode, head.as_str().to_owned(), file.path.clone()),
                None => (0, none, file.path.clone()),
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
