//! The session's answers, in one list (#1351): each a request, what it was
//! given for and the digest of the call it was given at. What one covers is
//! Core's proved `authority::covers` over the statements
//! `authority::answer` made of it, and `/approvals` lists and revokes from
//! here alone.
use super::web_cover::shown_words;
use crate::{
    engine::Engine,
    event::{Command, Granted},
};
use writfold_core::native::authority::{self, Act, At, Effect, Run, Said};

/// What one answer for the session was given for.
#[derive(Debug)]
pub(crate) enum Form {
    /// The leading words of a command, for the network.
    Words(Vec<String>),
    /// The very run a box showed, with no sandbox.
    Run { words: Vec<String>, run: Run },
    /// The pages of one web origin.
    Origin(String),
    /// Folders to read.
    Folders(Vec<String>),
    /// A folder kept across sessions in the operator's own file (#1314).
    KeptFolder {
        tree: String,
        session_tree: String,
        path: String,
        work_id: u64,
    },
    /// Commits on one branch of one work folder (`None`: the work tree,
    /// #1293). A branch of one repository is not that of another.
    Branch {
        folder: Option<String>,
        name: String,
    },
    /// The network in `flow`, for every contained command (#1297).
    Network,
}

#[derive(Debug)]
pub(crate) struct Session {
    pub id: u64,
    pub digest: String,
    pub form: Form,
    /// What it says; none for a run, which `authority::again` compares.
    said: Vec<Said>,
}

/// An effect as the covers read it: the act, how far, and the name.
pub(super) fn asked(act: Act, at: At, name: Vec<u64>) -> Effect {
    Effect {
        act,
        at,
        name,
        call: 0,
    }
}

impl Session {
    /// Whether what it says is about `effect`.
    pub(super) fn covers(&self, effect: &Effect) -> bool {
        (self.said.iter()).any(|said| authority::covers(said.scope(), effect))
    }

    fn words(&self) -> Option<String> {
        match &self.form {
            Form::Words(words) | Form::Run { words, .. } => Some(shown_words(words)),
            Form::Origin(origin) => Some(format!("pages of {origin}")),
            Form::Folders(_) | Form::KeptFolder { .. } | Form::Branch { .. } | Form::Network => {
                None
            }
        }
    }

    fn row(&self) -> Granted {
        let (reach, words) = match &self.form {
            Form::Words(words) => ("the network", shown_words(words)),
            Form::Run { words, .. } => ("no sandbox, this exact command", shown_words(words)),
            Form::Origin(origin) => ("the network", format!("pages of {origin}")),
            Form::Folders(paths) => ("folders, read-only", paths.join(" ")),
            Form::KeptFolder { path, .. } => ("folders, read-only (kept)", path.clone()),
            Form::Branch { folder, name } => (
                "commits",
                match folder {
                    Some(folder) => format!("on {name} in {folder}"),
                    None => format!("on {name}"),
                },
            ),
            Form::Network => ("the network", "every contained command".to_owned()),
        };
        Granted {
            id: self.id,
            once: false,
            reach: reach.to_owned(),
            words,
            digest: self.digest.clone(),
        }
    }
}

impl Engine {
    /// Keep one answer: `asked` are the effects it says yes to, each with
    /// how many words of its name the answer is as wide as, or none for the
    /// whole act.
    pub(super) fn hold(
        &mut self,
        form: Form,
        asked: &[(Effect, Option<usize>)],
        digest: String,
        out: &mut Vec<Command>,
    ) {
        self.next_approval = self.next_approval.saturating_add(1);
        let id = self.next_approval;
        let said = (asked.iter())
            .filter_map(|(effect, wide)| match wide {
                Some(words) => authority::answer(id, effect, Some(*words)),
                None => authority::answer_whole(id, effect),
            })
            .collect();
        self.answers.push(Session {
            id,
            digest,
            form,
            said,
        });
        self.show_approvals(out);
    }

    /// Whether an answer of a form `of` accepts is about `effect`.
    pub(super) fn answered(&self, of: fn(&Form) -> bool, effect: &Effect) -> bool {
        (self.answers.iter()).any(|held| of(&held.form) && held.covers(effect))
    }

    /// A resume keeps the folders and the network, and no other answer.
    pub(in crate::engine) fn forget_on_resume(&mut self, out: &mut Vec<Command>) {
        let before = self.answers.len();
        self.answers.retain(|held| {
            matches!(
                held.form,
                Form::Folders(_) | Form::KeptFolder { .. } | Form::Network
            )
        });
        if self.answers.len() != before {
            self.show_approvals(out);
        }
    }

    /// Every approval given: those in force, then those spent.
    pub(in crate::engine) fn granted(&self) -> Vec<Granted> {
        let held = self.answers.iter().map(Session::row);
        let mut all: Vec<_> = held.chain(self.once.iter().cloned()).collect();
        all.sort_by_key(|g| g.id);
        all
    }

    /// The session approvals of commands and pages in force, as words.
    pub fn approvals(&self) -> Vec<(u64, String)> {
        (self.answers.iter())
            .filter_map(|held| Some((held.id, held.words()?)))
            .collect()
    }

    /// The folders kept for the session, for a resume to say.
    pub fn kept_folders(&self) -> Vec<String> {
        let mut out = Vec::new();
        for held in &self.answers {
            match &held.form {
                Form::Folders(paths) => out.extend(paths.iter().cloned()),
                Form::KeptFolder { path, .. } => out.push(path.clone()),
                Form::Words(_)
                | Form::Run { .. }
                | Form::Origin(_)
                | Form::Branch { .. }
                | Form::Network => {}
            }
        }
        out
    }

    /// One word as a name.
    pub(super) fn one_name(&self, word: &str) -> Vec<u64> {
        self.names.numbers(&[word.to_owned()])
    }
}
