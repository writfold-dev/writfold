//! Work folders (#1293): second folders the session treats as its work
//! tree. Who may make one, which folder may be one and what it covers are
//! the proved `native::approval::{grants_work, workable, covers_work}`;
//! this keeps the list and says what changed.
use super::{super::Engine, folders::components};
use crate::{
    event::{Command, Shown, View, WorkAsk, WorkBy, WorkPlace},
    id::AgentId,
    tool::Call,
};
use writfold_core::native::approval::{self, Answer};

/// One work folder.
#[derive(Debug)]
pub(crate) struct Folder {
    pub id: u64,
    /// Canonical.
    pub path: String,
}

/// Why `place` can never be a work folder.
pub(super) fn why_not(place: WorkPlace) -> &'static str {
    if place.holds_home {
        "it is your home folder or holds it"
    } else if place.holds_tree {
        "it holds the work tree"
    } else if place.sign_in {
        "it may hold a sign-in"
    } else if place.tool_root {
        "it is a tool root or holds one"
    } else if place.reserved {
        "it is Git's, `.writfold/` or the KB, which no tool writes"
    } else if place.unlooked {
        "it is too big to look through for the repositories in it"
    } else {
        "only you can add one"
    }
}

impl Engine {
    /// The work folders, oldest first.
    pub fn work_folders(&self) -> Vec<String> {
        self.work.iter().map(|folder| folder.path.clone()).collect()
    }

    /// Whether every one of `asked` is a work folder or lies in one.
    pub(in crate::engine) fn in_work(&self, asked: &[&Shown]) -> bool {
        let granted: Vec<Vec<u64>> = (self.work.iter())
            .map(|folder| components(&self.names, &folder.path))
            .collect();
        let asked: Vec<approval::Folder> = asked
            .iter()
            .map(|shown| super::folders::folder(&self.names, shown))
            .collect();
        approval::covers_work(&granted, &asked)
    }

    /// The folders a yes with "work in this folder" would add: those the
    /// call asks to write that may be one and are not yet.
    pub(in crate::engine) fn work_offered(&self, call: &Call) -> Vec<String> {
        let offered = |shown: &&Shown| {
            shown.write
                && !self.in_work(&[*shown])
                && approval::grants_work(WorkBy::Box, Some(Answer::Session), shown.place)
        };
        (call.shows.iter().filter(offered))
            .map(|shown| shown.path.clone())
            .collect()
    }

    /// Those folders, and the repositories inside them.
    pub(in crate::engine) fn work_offer(&self, call: &Call) -> (Vec<String>, u32) {
        let paths = self.work_offered(call);
        let inside = (call.shows.iter())
            .filter(|shown| paths.contains(&shown.path))
            .fold(0_u32, |sum, shown| sum.saturating_add(shown.repos));
        (paths, inside)
    }

    /// The box's `instead` row (#1295) does not ask for a work folder that
    /// is one already.
    pub(in crate::engine) fn worked_already(&self, call: &Call, instead: &mut String) {
        let written: Vec<&Shown> = call.shows.iter().filter(|shown| shown.write).collect();
        if !written.is_empty() && self.in_work(&written) {
            crate::rung::in_work_already(instead);
        }
    }

    /// Add `path`, unless it is in a work folder already.
    pub(super) fn add_work(&mut self, path: &str) -> bool {
        let held = self.work.iter().any(|folder| folder.path == path);
        if !held {
            self.next_work = self.next_work.saturating_add(1);
            self.work.push(Folder {
                id: self.next_work,
                path: path.to_owned(),
            });
        }
        !held
    }

    /// The operator answered the box of `call` with "work in this folder".
    pub(in crate::engine) fn keep_work(&mut self, call: &Call, out: &mut Vec<Command>) {
        let paths = self.work_offered(call);
        let mut added = false;
        for path in &paths {
            added |= self.add_work(path);
        }
        if added {
            self.tell_work(&format!("now a work folder: {}", paths.join(" ")), out);
        }
    }

    pub(in crate::engine) fn work_asked(&mut self, ask: WorkAsk, out: &mut Vec<Command>) {
        let said = match ask {
            WorkAsk::Add { path, place, by } => {
                if !approval::grants_work(by, None, place) {
                    format!("{path} is not a work folder: {}", why_not(place))
                } else if self.add_work(&path) {
                    format!("now a work folder: {path}")
                } else {
                    format!("{path} is a work folder already")
                }
            }
            WorkAsk::Drop { id } => {
                let found = self.work.iter().position(|folder| folder.id == id);
                match found {
                    Some(at) => {
                        let gone = self.work.remove(at).path;
                        format!("{gone} is no longer a work folder: its files stay as they are")
                    }
                    None => format!("no work folder {id}"),
                }
            }
            WorkAsk::Gone { path } => {
                self.work.retain(|folder| folder.path != path);
                format!(
                    "{path} is gone, leads elsewhere or may not be one now, so it is not a work folder any more"
                )
            }
            WorkAsk::List => {
                let rows: Vec<String> = (self.work.iter())
                    .map(|folder| format!("  {}  {}", folder.id, folder.path))
                    .collect();
                if rows.is_empty() {
                    "no work folder but the work tree · /work DIR adds one".to_owned()
                } else {
                    format!(
                        "work folders, besides the work tree\n{}\n/work drop N ends one",
                        rows.join("\n")
                    )
                }
            }
        };
        self.tell_work(&said, out);
    }

    pub(super) fn tell_work(&self, said: &str, out: &mut Vec<Command>) {
        out.push(Command::Work(self.work_folders()));
        out.push(Command::Show(View::Work {
            folders: self.work_folders(),
        }));
        out.push(Command::Show(View::Notice {
            agent: AgentId::MAIN,
            text: said.to_owned(),
        }));
    }
}
