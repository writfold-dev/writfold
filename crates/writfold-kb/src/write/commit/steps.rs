//! The three steps: build the commit with no index, give the shared index
//! the plan's entries, move the branch from the tip the commit stands on.
use super::note::{self, Note, Noted, State};
use super::{Probe, Step, said};
use crate::workspace::{GitTool, Repo, Workspace, budgets};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use writfold_runtime::git::start::Programs;
use writfold_runtime::git::{
    GitExecutable, KbAs, KbEntry, KbLook, KbRepository, kb_batch_check, kb_fast_import,
    kb_hash_paths, kb_index_add, kb_index_set, kb_look, kb_ref_transaction, kb_vars,
};

/// How often the commit is built again when the branch moved.
const TRIES: u32 = 3;

/// Why a plan was not committed.
pub(super) enum Stop {
    /// Git is in the middle of something, or a command failed: the next
    /// write verb tries again.
    Later(String),
    /// Writfold will not commit these files; said once, never tried again.
    Never(String),
}

impl<E: std::fmt::Display> From<E> for Stop {
    fn from(error: E) -> Self {
        Self::Later(error.to_string())
    }
}

/// Git's own state that forbids a commit, read from this work tree's Git
/// directory: no Git is started to find out.
fn busy(repo: &Repo) -> Option<String> {
    const MARKERS: [(&str, &str); 7] = [
        ("MERGE_HEAD", "a merge is open"),
        ("CHERRY_PICK_HEAD", "a cherry-pick is open"),
        ("REVERT_HEAD", "a revert is open"),
        ("BISECT_LOG", "a bisect is running"),
        ("rebase-merge", "a rebase is open"),
        ("rebase-apply", "a rebase or am is open"),
        (
            "sequencer",
            "a cherry-pick or revert of several commits is open",
        ),
    ];
    if let Some((_, why)) = MARKERS
        .iter()
        .find(|(file, _)| repo.git_dir.join(file).exists())
    {
        return Some((*why).to_owned());
    }
    note::branch(repo)
        .is_none()
        .then(|| "HEAD is detached".to_owned())
}

/// The operator, from `git var -l`.
struct Operator {
    author: String,
    committer: String,
    excludes: Option<String>,
}

impl Operator {
    fn read(vars: &str) -> Result<Self, Stop> {
        let value = |key: &str| {
            vars.lines()
                .rev()
                .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        };
        // Git would guess an identity from the machine's names; Writfold
        // takes only one that somebody set.
        let set =
            |config: &str, env: &str| value(config).is_some() || std::env::var_os(env).is_some();
        let named =
            set("user.name", "GIT_COMMITTER_NAME") && set("user.email", "GIT_COMMITTER_EMAIL");
        match (
            named,
            value("GIT_AUTHOR_IDENT"),
            value("GIT_COMMITTER_IDENT"),
        ) {
            (true, Some(author), Some(committer)) => Ok(Self {
                author: author.to_owned(),
                committer: committer.to_owned(),
                excludes: value("core.excludesfile").map(str::to_owned),
            }),
            _ => Err(Stop::Later(
                "Git has no user.name and user.email; next: git config --global user.name NAME \
                 && git config --global user.email EMAIL"
                    .to_owned(),
            )),
        }
    }
}

pub(super) struct Commits<'a> {
    ws: &'a Workspace,
    repo: &'a Repo,
    state: &'a Path,
    probe: Probe,
}

/// What is committed of one note.
struct Plan<'a> {
    note: &'a Note,
    state: State,
    /// The published files that `HEAD` does not hold yet, with their blobs.
    files: Vec<(String, String, u32)>,
    /// `(published, planned)` where the plan was cut.
    part: Option<(usize, usize)>,
}

impl Plan<'_> {
    fn subject(&self) -> String {
        let cut = self.part.map_or_else(String::new, |(n, of)| {
            format!(" (part: {n} of {of} files of an unfinished write)")
        });
        let words = format!("kb: {} {}", self.note.verb, self.note.subject);
        format!("{}{cut}", words.trim_end())
    }

    fn message(&self) -> String {
        let mut message = format!("{}\n\nWritfold-Verb: {}\n", self.subject(), self.note.verb);
        for (key, value) in [("Run", &self.note.run), ("Session", &self.note.session)] {
            if let Some(value) = value {
                message.push_str(&format!("Writfold-{key}: {value}\n"));
            }
        }
        if let Some((n, of)) = self.part {
            message.push_str(&format!("Writfold-Part: {n}/{of}\n"));
        }
        if self.state == State::Recovered {
            message.push_str("Writfold-Recovered: true\n");
        }
        message
    }

    fn stream(&self, operator: &Operator, tip: Option<&str>) -> Vec<u8> {
        let message = self.message();
        let mut out = format!(
            "commit refs/writfold/pending/{}\nmark :1\nauthor {}\ncommitter {}\ndata {}\n{message}",
            self.note.id,
            operator.author,
            operator.committer,
            message.len(),
        );
        if let Some(tip) = tip {
            out.push_str(&format!("from {tip}\n"));
        }
        for (path, blob, mode) in &self.files {
            out.push_str(&format!("M {mode:o} {blob} {path}\n"));
        }
        out.push_str("\nget-mark :1\ndone\n");
        out.into_bytes()
    }
}

/// The files of `note` that the verb published: a prefix in the order it
/// writes them, each with the noted bytes. What follows was never written:
/// a new file that is not there, or an old one still with its old bytes.
fn published<'n>(note: &'n Note, root: &Path) -> Result<Vec<&'n Noted>, Stop> {
    let count = (note.paths.iter())
        .take_while(|one| one.published(root))
        .count();
    if let Some(changed) = note
        .paths
        .iter()
        .skip(count)
        .find(|one| !one.untouched(root))
    {
        return Err(Stop::Never(format!(
            "{} was changed after it was written; what is yours stays yours to commit",
            changed.path
        )));
    }
    Ok(note.paths.iter().take(count).collect())
}

/// What forbids committing `file`, given what Git says of it.
fn also_yours(file: &Noted, blob: &str, entry: &KbEntry) -> Option<Stop> {
    let never = |why: &str| Some(Stop::Never(format!("{} {why}", file.path)));
    let index = entry.index.as_ref().map(|id| id.as_str());
    let head = entry.head.as_ref().map(|id| id.as_str());
    if entry.staged == 'U' {
        return never("is not merged");
    }
    // An entry that already has our blob is our own, left by a stop.
    if !entry.untracked && entry.staged != '.' && index != Some(blob) {
        return never("has a staged change of yours");
    }
    match (&file.base, head) {
        (None, Some(head)) if head != blob => never("is in HEAD with other bytes"),
        (Some(_), None) => never("was not committed before this write"),
        (Some(base), Some(head)) if head != blob && !base.iter().any(|id| id == head) => {
            never("had an open change before this write")
        }
        _ => None,
    }
}

impl<'a> Commits<'a> {
    pub(super) fn new(ws: &'a Workspace, repo: &'a Repo, state: &'a Path, probe: Probe) -> Self {
        Self {
            ws,
            repo,
            state,
            probe,
        }
    }

    fn say(&self, line: String) {
        self.ws.trace().commits.push(line);
    }

    /// Commit what earlier verbs left, one plan at a time, oldest first.
    pub(super) fn recover(&self) {
        for note in Note::all(self.state) {
            if note.left.is_none() {
                self.commit(note, State::Recovered);
            }
        }
    }

    /// Commit one note's plan, or say why not.
    pub(super) fn commit(&self, note: Note, state: State) {
        match self.attempt(&note, state) {
            Ok(Some(line)) => {
                note.remove(self.state);
                self.say(line);
            }
            Ok(None) => note.remove(self.state),
            Err(Stop::Later(why)) => {
                if state == State::Own {
                    self.say(said::not_committed(&format!(
                        "{why}; the next write commits it"
                    )));
                }
            }
            Err(Stop::Never(why)) => {
                self.say(said::not_committed(&why));
                let mut left = note;
                left.left = Some(why);
                if let Err(error) = left.save(self.state) {
                    self.say(format!("the note of it could not be kept: {error}"));
                }
            }
        }
    }

    /// The line to say once the plan is committed; `None` when there is
    /// nothing of it to commit.
    fn attempt(&self, note: &Note, state: State) -> Result<Option<String>, Stop> {
        let there = published(note, &self.ws.root)?;
        if there.is_empty() {
            return Ok(None);
        }
        if let Some(why) = busy(self.repo) {
            return Err(Stop::Later(why));
        }
        let branch = note::branch(self.repo);
        if note.branch.is_some() && note.branch != branch {
            return Err(Stop::Never(format!(
                "it was written on {}, and HEAD is on another branch",
                note.branch.as_deref().unwrap_or_default()
            )));
        }
        let tool = GitTool::locate()?;
        let git = tool.admit()?;
        let cancelled = AtomicBool::new(false);
        let with = self.with(&git, &cancelled)?;
        let operator = Operator::read(&kb_vars(with)?)?;
        for _ in 0..TRIES {
            match self.once(with, &operator, note, state, &there)? {
                Built::Done(line) => return Ok(line),
                Built::Moved => {}
            }
        }
        self.give_up(with, note, &there)?;
        Err(Stop::Later("the branch moved three times".to_owned()))
    }

    fn with<'g>(
        &'g self,
        git: &'g GitExecutable<'g>,
        cancelled: &'g AtomicBool,
    ) -> Result<KbAs<'g>, Stop> {
        Ok(KbAs {
            executable: git,
            repository: KbRepository {
                git_dir: &self.repo.git_dir,
                work_tree: Some(&self.repo.work_tree),
                // A clean filter the repository names applies, as `git add`
                // would apply it.
                programs: Programs::Checked,
            },
            budgets: budgets()?,
            cancelled,
        })
    }

    /// Look, classify, build, index, move the branch: once.
    fn once(
        &self,
        with: KbAs<'_>,
        operator: &Operator,
        note: &Note,
        state: State,
        there: &[&Noted],
    ) -> Result<Built, Stop> {
        let paths: Vec<String> = there.iter().map(|one| one.path.clone()).collect();
        let look = kb_look(with, &paths, operator.excludes.as_deref())?;
        if look.branch.is_none() {
            return Err(Stop::Later("HEAD is detached".to_owned()));
        }
        let blobs = kb_hash_paths(with, &paths)?;
        let blobs: Vec<&str> = blobs.iter().map(|id| id.as_str()).collect();
        let files = self.ours(with, &look, there, &blobs)?;
        if files.is_empty() {
            return Ok(Built::Done(None));
        }
        let part = (there.len() < note.paths.len()).then(|| (there.len(), note.paths.len()));
        let plan = Plan {
            note,
            state,
            files,
            part,
        };
        self.publish(with, operator, &plan, &look)
    }

    /// The files of `there` that are to be committed, or why none is.
    fn ours(
        &self,
        with: KbAs<'_>,
        look: &KbLook,
        there: &[&Noted],
        blobs: &[&str],
    ) -> Result<Vec<(String, String, u32)>, Stop> {
        let mut files = Vec::new();
        let mut unnamed = Vec::new();
        for (file, blob) in there.iter().zip(blobs) {
            let entries: Vec<&KbEntry> = (look.entries.iter())
                .filter(|e| e.path == file.path)
                .collect();
            if entries.is_empty() {
                unnamed.push((*file, *blob));
                continue;
            }
            if let Some(stop) = entries.iter().find_map(|e| also_yours(file, blob, e)) {
                return Err(stop);
            }
            let in_head = entries
                .iter()
                .any(|e| e.head.as_ref().is_some_and(|h| h.as_str() == *blob));
            if !in_head {
                let executable = entries.iter().any(|e| e.work_mode == 0o100_755);
                let mode = if executable { 0o100_755 } else { 0o100_644 };
                files.push((file.path.clone(), (*blob).to_owned(), mode));
            }
        }
        self.clean_or_unseen(with, look, &unnamed)?;
        Ok(files)
    }

    /// A path Git says nothing of: `HEAD` holds our bytes, or Git does not
    /// look at it.
    fn clean_or_unseen(
        &self,
        with: KbAs<'_>,
        look: &KbLook,
        unnamed: &[(&Noted, &str)],
    ) -> Result<(), Stop> {
        if unnamed.is_empty() {
            return Ok(());
        }
        let below = |path: &str| {
            look.entries
                .iter()
                .any(|e| e.path.ends_with('/') && path.starts_with(&e.path))
        };
        if let Some((file, _)) = unnamed.iter().find(|(file, _)| below(&file.path)) {
            return Err(Stop::Never(format!(
                "{} is in another repository",
                file.path
            )));
        }
        let names: Vec<String> = match &look.head {
            Some(_) => unnamed
                .iter()
                .map(|(file, _)| format!("HEAD:{}", file.path))
                .collect(),
            None => Vec::new(),
        };
        let held = match names.is_empty() {
            true => Vec::new(),
            false => kb_batch_check(
                with.executable,
                with.repository,
                &names,
                with.budgets,
                with.cancelled,
            )?,
        };
        for (at, (file, blob)) in unnamed.iter().enumerate() {
            let why = match held.get(at).and_then(Option::as_ref) {
                Some((id, _)) if id.as_str() == *blob => continue,
                Some(_) => "is one Git does not watch (skip-worktree or assume-unchanged)",
                None => "is ignored or lies in another repository",
            };
            return Err(Stop::Never(format!("{} {why}", file.path)));
        }
        Ok(())
    }

    fn publish(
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
    fn give_up(&self, with: KbAs<'_>, note: &Note, there: &[&Noted]) -> Result<(), Stop> {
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

enum Built {
    /// With the line to say, where something was committed.
    Done(Option<String>),
    /// The branch moved: build again.
    Moved,
}
