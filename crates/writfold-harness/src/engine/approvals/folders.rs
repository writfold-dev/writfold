//! A session approval for read-only folders (#981): what was granted, what
//! a later call is covered for, and why a box offers no answer for the
//! session. Every cover is decided in `native::approval`; this only interns
//! the paths.
use super::super::{Engine, ask::numbers, questions::argv};
use super::web_cover::session_words;
use crate::{
    event::{Command, Shown},
    standings::{Reach, lasting, reaches},
    tool::Call,
};
use writfold_core::native::{
    absent::{self, Giver},
    approval::{self, Folder, Standing},
};

/// Folders the operator let calls read until the session ends.
#[derive(Debug)]
pub(crate) struct Kept {
    pub id: u64,
    /// Canonical paths, exactly the ones the box showed.
    pub paths: Vec<String>,
    /// Given for a call that left its command running: it covers a call
    /// that does not, and never the other way round.
    pub lasting: bool,
    pub digest: String,
}

/// A path as the proved kernel reads it: its components, interned.
fn components(path: &str) -> Vec<u64> {
    let parts: Vec<String> = (path.split('/'))
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    numbers(&parts)
}

pub(in crate::engine) fn folder(shown: &Shown) -> Folder {
    Folder {
        path: components(&shown.path),
        write: shown.write,
        secret: shown.signin,
    }
}

impl Engine {
    fn stands(&self, reach: Reach) -> Standing {
        approval::standing(self.mode(), reach.class(), self.standings.declared(reach))
    }

    /// Whether a session approval counts in this sitting: Core's proved
    /// `native::absent::counts` (#1071). No journal line says who gave one,
    /// and only an operator can give one here.
    pub(super) fn approvals_count(&self) -> bool {
        absent::counts(!self.no_operator, Giver::Unsaid)
    }

    /// Whether a session approval covers every folder the call asks for,
    /// and the calling agent may read them.
    fn folders_covered(&self, call: &Call) -> bool {
        let held = |lasting: bool| -> Vec<Vec<u64>> {
            (self.kept.iter().filter(|kept| kept.lasting == lasting))
                .flat_map(|kept| kept.paths.iter().map(|path| components(path)))
                .collect()
        };
        let asked: Vec<Folder> = call.shows.iter().map(folder).collect();
        let cleared = approval::session_rungs(
            approval::covers_folders(&held(false), &held(true), &asked, lasting(call)),
            false,
        );
        let grants = self.agents.get(&call.agent).map(|agent| agent.grants);
        self.approvals_count()
            && grants.is_some_and(|grants| approval::child_rungs(grants, cleared).folders)
    }

    /// What the call still reaches for: its folders drop out when they ask
    /// the operator and a session approval covers them. A folder rung that
    /// is off stays off.
    pub(in crate::engine) fn reaching(&self, call: &Call) -> Vec<Reach> {
        let mut all = reaches(call);
        if all.contains(&Reach::Folders)
            && self.stands(Reach::Folders) == Standing::Ask
            && self.folders_covered(call)
        {
            all.retain(|reach| *reach != Reach::Folders);
            if all.is_empty() {
                all.push(Reach::Observe);
            }
        }
        all
    }

    /// Whether the call's folders need no answer of their own.
    pub(super) fn folders_clear(&self, call: &Call) -> bool {
        !self.reaching(call).contains(&Reach::Folders)
            || self.stands(Reach::Folders) == Standing::Held
    }

    /// The folders a session answer to this call would keep: those asked
    /// read-only that hold no sign-in, when the folders are what is asked.
    pub(in crate::engine) fn offered(&self, call: &Call) -> Vec<String> {
        let asks = self.reaching(call).contains(&Reach::Folders)
            && self.stands(Reach::Folders) == Standing::Ask;
        if !asks {
            return Vec::new();
        }
        let grantable = |shown: &&Shown| approval::grantable(&folder(shown));
        let kept = call.shows.iter().filter(grantable);
        kept.map(|shown| shown.path.clone()).collect()
    }

    /// The folders the call asks for that are shown already.
    pub(in crate::engine) fn already_shown(&self, call: &Call) -> Vec<String> {
        let covered = reaches(call).contains(&Reach::Folders)
            && !self.reaching(call).contains(&Reach::Folders);
        if !covered {
            return Vec::new();
        }
        call.shows.iter().map(|shown| shown.path.clone()).collect()
    }

    /// Keep the folders the box offered for this call.
    pub(in crate::engine) fn keep(&mut self, call: &Call, out: &mut Vec<Command>) {
        let paths = self.offered(call);
        if paths.is_empty() {
            return;
        }
        self.next_approval = self.next_approval.saturating_add(1);
        self.kept.push(Kept {
            id: self.next_approval,
            paths,
            lasting: lasting(call),
            digest: self.digest.of(call),
        });
        self.show_approvals(out);
    }

    /// The folders kept for the session, for a resume to say.
    pub fn kept_folders(&self) -> Vec<String> {
        (self.kept.iter())
            .flat_map(|kept| kept.paths.iter().cloned())
            .collect()
    }

    /// Why each thing the call reaches for is asked, a row each.
    pub(in crate::engine) fn why_asked(&self, call: &Call) -> Vec<String> {
        let confirm = |reach: Reach| {
            let declared = self.standings.declared(reach);
            let auto = approval::standing(approval::Mode::Auto, reach.class(), declared);
            auto != Standing::Ask
        };
        let mut rows: Vec<String> = (self.reaching(call).into_iter())
            .filter(|reach| self.stands(*reach) == Standing::Ask)
            .map(|reach| match reach {
                Reach::Outside => format!("{}: always asked", reach.words()),
                Reach::Observe
                | Reach::Change
                | Reach::Network
                | Reach::Folders
                | Reach::Deliver
                | Reach::Publish
                | Reach::Web => {
                    let why = if confirm(reach) {
                        "confirm mode is on"
                    } else {
                        "your settings say it asks"
                    };
                    format!("{}: {why}", reach.words())
                }
            })
            .collect();
        if rows.is_empty() {
            rows.push("a rule of this project asks".to_owned());
        }
        rows
    }

    /// Why something the call asks has no answer for the session.
    pub(in crate::engine) fn why_once(&self, call: &Call) -> Vec<String> {
        let asked: Vec<Reach> = (self.reaching(call).into_iter())
            .filter(|reach| self.stands(*reach) == Standing::Ask)
            .collect();
        let mut rows = Vec::new();
        if asked.contains(&Reach::Folders) {
            for shown in &call.shows {
                if shown.write {
                    rows.push(format!(
                        "{}: a folder to write is asked every time",
                        shown.path
                    ));
                } else if shown.signin {
                    rows.push(format!(
                        "{}: may hold a sign-in, so it is asked every time",
                        shown.path
                    ));
                }
            }
            if call.shows.is_empty() {
                rows.push("a folder named here cannot be resolved".to_owned());
            }
        }
        if asked.contains(&Reach::Outside) || asked.contains(&Reach::Network) {
            match session_words(call).map(|words| words.len()) {
                _ if Self::held_reach(call).is_none() => {}
                None if argv(call).is_none() => rows.push(
                    "this command is read by a shell, so its words cannot be remembered".to_owned(),
                ),
                Some(1) => rows.push("a command of one word is too wide to remember".to_owned()),
                _ => {}
            }
        }
        rows
    }
}
