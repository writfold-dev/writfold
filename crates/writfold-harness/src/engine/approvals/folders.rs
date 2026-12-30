//! A session approval for read-only folders (#981): what was granted, what
//! a later call is covered for, and why a box offers no answer for the
//! session. Every cover is decided in `native::approval`; this only interns
//! the paths.
use super::super::{Engine, questions::argv};
use super::{
    held::{Form, asked},
    web_cover::session_words,
};
use crate::wants::Names;
use crate::{
    event::{Command, Shown},
    standings::Reach,
    tool::{Call, Kind},
};
use writfold_core::native::{
    absent::{self, Giver},
    approval::{self, Folder, Standing},
    authority::{self, Act, At, By, Effect, Said},
};

/// A path as the proved kernel reads it: its components, interned.
pub(super) fn components(names: &Names, path: &str) -> Vec<u64> {
    let parts: Vec<String> = (path.split('/'))
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    names.numbers(&parts)
}

/// Reading `path` as an answer for it would be asked, with how many words.
pub(super) fn read_effect(names: &Names, path: &str) -> (Effect, Option<usize>) {
    let name = components(names, path);
    let wide = name.len();
    (asked(Act::Read, At::Beyond, name), Some(wide))
}

fn read(names: &Names, path: &str) -> (Effect, Option<usize>) {
    read_effect(names, path)
}

/// The effect of showing `shown`: a write is another act, and a folder that
/// may hold a sign-in is guarded, so no answer for the session is about it.
fn wanted(names: &Names, shown: &Shown) -> Effect {
    let act = if shown.write { Act::Write } else { Act::Read };
    let at = if shown.signin {
        At::Guarded
    } else {
        At::Beyond
    };
    asked(act, at, components(names, &shown.path))
}

pub(super) fn folder(names: &Names, shown: &Shown) -> Folder {
    Folder {
        path: components(names, &shown.path),
        write: shown.write,
        secret: shown.signin,
    }
}

impl Engine {
    /// Whether a session approval counts in this sitting: Core's proved
    /// `native::absent::counts` (#1071). No journal line says who gave one,
    /// and only an operator can give one here.
    pub(in crate::engine) fn approvals_count(&self) -> bool {
        absent::counts(!self.no_operator, Giver::Unsaid)
    }

    /// Whether a session approval covers every folder the call asks for,
    /// and the calling agent may read them. A work folder is read as an
    /// answer for it would be.
    pub(in crate::engine) fn folders_covered(&self, call: &Call) -> bool {
        // A work folder covers reading and writing; what is left is read.
        let mut left = (call.shows.iter())
            .filter(|shown| !(shown.write && self.in_work(&[shown])))
            .peekable();
        if left.peek().is_none() {
            return !call.shows.is_empty();
        }
        let work: Vec<Said> = (self.work.iter())
            .filter_map(|work| {
                let (effect, wide) = read(&self.names, &work.path);
                authority::answer(0, &effect, wide)
            })
            .collect();
        let all = left.all(|shown| {
            let effect = wanted(&self.names, shown);
            let one = folder(&self.names, shown);
            let kept_hit = self.answers.iter().any(|held| match &held.form {
                Form::KeptFolder {
                    tree,
                    session_tree,
                    path,
                    ..
                } => {
                    let kf = approval::KeptFolder {
                        tree: components(&self.names, tree),
                        path: components(&self.names, path),
                        write: false,
                    };
                    let sess = components(&self.names, session_tree);
                    approval::covers_kept(
                        approval::KeptBy::Operator,
                        !self.no_operator,
                        &sess,
                        &kf,
                        std::slice::from_ref(&one),
                    )
                }
                _ => false,
            });
            kept_hit
                || self.answered(|form| matches!(form, Form::Folders(_)), &effect)
                || (work.iter()).any(|said| authority::covers(said.scope(), &effect))
        });
        let reads = self
            .agents
            .get(&call.agent)
            .is_some_and(|agent| agent.holds(Act::Read));
        self.approvals_count() && all && reads
    }

    /// What the call still reaches for: its folders drop out when they ask
    /// the operator and a session approval covers them. A folder rung that
    /// is off stays off.
    pub(in crate::engine) fn reaching(&self, call: &Call) -> Vec<Reach> {
        let mut all = self.reaches_of(call);
        if !all.contains(&Reach::Folders) {
            return all;
        }
        // Folders that are all work folders are the tree (`with_work`),
        // whatever the folder rung stands at.
        let worked =
            !call.shows.is_empty() && (call.shows.iter()).all(|shown| self.in_work(&[shown]));
        if worked || (self.stands(Reach::Folders) == Standing::Ask && self.folders_covered(call)) {
            all.retain(|reach| *reach != Reach::Folders);
            // A write in a work folder is a write of the tree.
            if call.shows.iter().any(|shown| shown.write) && !all.contains(&Reach::Change) {
                all.push(Reach::Change);
            }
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
        let grantable = |shown: &&Shown| {
            !self.in_work(&[*shown]) && approval::grantable(&folder(&self.names, shown))
        };
        let kept = call.shows.iter().filter(grantable);
        kept.map(|shown| shown.path.clone()).collect()
    }

    /// The folders the call asks for that are shown already.
    pub(in crate::engine) fn already_shown(&self, call: &Call) -> Vec<String> {
        let covered = self.reaches_of(call).contains(&Reach::Folders)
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
        // The root has no words, and the kernel gives no answer for it.
        let asked: Vec<_> = paths.iter().map(|path| read(&self.names, path)).collect();
        let digest = self.digest.of(call);
        self.hold(Form::Folders(paths), &asked, digest, out);
    }

    /// Why each thing the call reaches for is asked, a row each.
    pub(in crate::engine) fn why_asked(&self, call: &Call) -> Vec<String> {
        let confirm = |reach: Reach| {
            let declared = self.standings.declared(reach);
            let auto = approval::standing(approval::Mode::Auto, reach.class(), Some(declared));
            auto != Standing::Ask
        };
        let rows: Vec<String> = (self.reaching(call).into_iter())
            .filter(|reach| self.stands(*reach) == Standing::Ask)
            .map(|reach| match reach {
                Reach::Outside => format!("{}: always asked", reach.words()),
                Reach::Observe
                | Reach::Change
                | Reach::Network
                | Reach::Folders
                | Reach::Deliver
                | Reach::Publish
                | Reach::Commit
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
            return self.asked_otherwise(call);
        }
        rows
    }

    /// The row when nothing the session's settings hold at `ask` explains a
    /// box: who asked, by what was noted of the call and Core's word on each
    /// effect asked about. Nobody is named who did not ask, so there may be
    /// none: a lent right has its own row.
    fn asked_otherwise(&self, call: &Call) -> Vec<String> {
        let row = |text: &str| vec![text.to_owned()];
        if call.shows.iter().any(|shown| shown.signin) {
            return row("a folder that may hold a sign-in: asked every time");
        }
        if self.ruled(call) {
            return row("a rule of this project asks");
        }
        if call.kind == Kind::Worktree {
            return row("every new worktree is asked about");
        }
        let said = self.said_of(call);
        let mut rows: Vec<String> = (self.asks_of(call).iter())
            .filter_map(|asked| asker(authority::decide(&said, asked, true, true).by))
            .map(str::to_owned)
            .collect();
        rows.dedup();
        rows
    }

    /// Why something the call asks has no answer for the session.
    pub(in crate::engine) fn why_once(&self, call: &Call) -> Vec<String> {
        let asked: Vec<Reach> = (self.reaching(call).into_iter())
            .filter(|reach| self.stands(*reach) == Standing::Ask)
            .collect();
        let mut rows = Vec::new();
        if asked.contains(&Reach::Folders) {
            for shown in call.shows.iter().filter(|shown| !self.in_work(&[*shown])) {
                if shown.write && self.work_offered(call).contains(&shown.path) {
                    continue;
                } else if shown.write {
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
                _ if self.held_reach(call).is_none() => {}
                None if argv(call).is_none() => rows.push(
                    "this command is read by a shell, so its words cannot be remembered".to_owned(),
                ),
                Some(1) if self.held_reach(call) == Some(approval::Reach::Network) => {
                    rows.push("a command of one word is too wide to remember".to_owned());
                }
                _ => {}
            }
        }
        rows
    }
}

/// Whose word asked, as a box says it. A `rule` here is one the engine said
/// for itself, since a site's is noted; a lacked right has its own row.
fn asker(by: By) -> Option<&'static str> {
    match by {
        By::Mode(_) => Some("confirm mode is on"),
        By::OwnFile => Some("your settings say it asks"),
        By::Project => Some("this project's settings say it asks"),
        By::Rule(_) | By::Parent | By::Reserved | By::Answer(_) | By::NoOperator | By::Nobody => {
            None
        }
    }
}
