//! What each harness file says, kept apart (#1350): a statement names the
//! file it comes from, and what no file says is no statement, so the mode
//! answers it.
use super::{Reach, Standings};
use writfold_core::native::approval::{Standing, effective};
use writfold_core::native::authority::{self, Act, At, Far, Name, Said, Scope, Word};

/// The operator's own file, as the refusals and result lines name it.
pub const OWN_FILE: &str = "your ~/.config/writfold/harness.toml";
pub use crate::tool::PROJECT_FILE;

/// Every reach a harness file gives a word to.
pub const DECLARED: [Reach; 8] = [
    Reach::Change,
    Reach::Network,
    Reach::Folders,
    Reach::Outside,
    Reach::Deliver,
    Reach::Publish,
    Reach::Commit,
    Reach::Web,
];

/// What one file says of each reach; `None` where it says nothing.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Words {
    pub change: Option<Standing>,
    pub network: Option<Standing>,
    pub folders: Option<Standing>,
    pub deliver: Option<Standing>,
    pub publish: Option<Standing>,
    /// The `commit` tool (#853).
    pub commit: Option<Standing>,
    pub web: Option<Standing>,
    pub outside: Option<Standing>,
}

impl Words {
    pub fn get(&self, reach: Reach) -> Option<Standing> {
        match reach {
            Reach::Observe => None,
            Reach::Change => self.change,
            Reach::Network => self.network,
            Reach::Folders => self.folders,
            Reach::Deliver => self.deliver,
            Reach::Publish => self.publish,
            Reach::Commit => self.commit,
            Reach::Web => self.web,
            Reach::Outside => self.outside,
        }
    }

    /// Where the word about `reach` is kept; reading has none.
    pub fn slot(&mut self, reach: Reach) -> Option<&mut Option<Standing>> {
        Some(match reach {
            Reach::Observe => return None,
            Reach::Change => &mut self.change,
            Reach::Network => &mut self.network,
            Reach::Folders => &mut self.folders,
            Reach::Deliver => &mut self.deliver,
            Reach::Publish => &mut self.publish,
            Reach::Commit => &mut self.commit,
            Reach::Web => &mut self.web,
            Reach::Outside => &mut self.outside,
        })
    }
}

/// What a reach does, and to what.
pub(crate) fn done(reach: Reach) -> (Act, At) {
    match reach {
        Reach::Observe => (Act::Read, At::Tree),
        Reach::Change => (Act::Write, At::Tree),
        Reach::Network => (Act::Reach, At::Beyond),
        Reach::Web => (Act::Fetch, At::Beyond),
        Reach::Folders => (Act::Read, At::Beyond),
        Reach::Outside => (Act::Run, At::Guarded),
        Reach::Deliver => (Act::Deliver, At::Tree),
        Reach::Publish => (Act::Publish, At::Tree),
        Reach::Commit => (Act::Commit, At::Tree),
    }
}

/// The scopes of a file's word about everything one reach does. Only a `no`
/// reaches outward: a hold or a question is about the reach's own rung, so
/// that `change` says nothing of what lies beyond the tree. A word about
/// publishing is one about pushing too, and a folder beyond the tree is
/// read and written.
fn scopes(reach: Reach, word: Word) -> Vec<Scope> {
    let (act, at) = done(reach);
    let mut acts = vec![act];
    if act == Act::Publish {
        acts.push(Act::Push);
    }
    if reach == Reach::Folders {
        acts.push(Act::Write);
    }
    let one = |act| {
        let lo = authority::far(act, at);
        let hi = match word {
            Word::No => Far::Reserved,
            Word::Ask | Word::Hold => lo,
        };
        Scope {
            act: Some(act),
            lo,
            hi,
            name: Name::Any,
            call: None,
        }
    };
    acts.into_iter().map(one).collect()
}

fn word_of(standing: Standing) -> Word {
    match standing {
        Standing::Held => Word::Hold,
        Standing::Ask => Word::Ask,
        Standing::Off => Word::No,
    }
}

impl Standings {
    /// The standing of a reach when no mode speaks: the files' words, a
    /// project's narrowing the operator's, else the built-in one.
    pub fn declared(&self, reach: Reach) -> Standing {
        let built_in = match reach {
            Reach::Observe => return Standing::Held,
            Reach::Change => Standing::Held,
            Reach::Network
            | Reach::Folders
            | Reach::Outside
            | Reach::Deliver
            | Reach::Publish
            | Reach::Commit
            | Reach::Web => Standing::Ask,
        };
        let own = self.operator.get(reach).unwrap_or(built_in);
        match self.project.get(reach) {
            Some(narrower) => effective(narrower, own),
            None => own,
        }
    }

    /// Set the operator's word about each reach listed.
    #[must_use]
    pub fn says(mut self, words: &[(Reach, Standing)]) -> Self {
        for (reach, standing) in words {
            if let Some(slot) = self.operator.slot(*reach) {
                *slot = Some(*standing);
            }
        }
        self
    }

    /// The files' words as statements, each by the file that said it.
    pub fn statements(&self) -> Vec<Said> {
        let mut all = Vec::new();
        for reach in DECLARED {
            if let Some(standing) = self.operator.get(reach) {
                let word = word_of(standing);
                let own = scopes(reach, word).into_iter();
                all.extend(own.map(|scope| authority::own_file(word, scope)));
            }
            if let Some(standing) = self.project.get(reach) {
                let word = word_of(standing);
                let theirs = scopes(reach, word).into_iter();
                all.extend(theirs.filter_map(|scope| authority::project(word, scope)));
            }
        }
        for st in &self.rules.statements {
            if st.target.is_some() {
                continue;
            }
            let act_at = match st.kind {
                super::ScopeKind::Read => Some((Act::Read, At::Beyond)),
                super::ScopeKind::Write => Some((Act::Write, At::Beyond)),
                super::ScopeKind::Push => Some((Act::Push, At::Beyond)),
                super::ScopeKind::Send => Some((Act::Send, At::Beyond)),
                _ => None,
            };
            let Some((act, at)) = act_at else {
                continue;
            };
            let word = st.table.word();
            let lo = authority::far(act, at);
            let hi = match word {
                Word::No => Far::Reserved,
                Word::Ask | Word::Hold => lo,
            };
            let scope = Scope {
                act: Some(act),
                lo,
                hi,
                name: Name::Any,
                call: None,
            };
            if st.own {
                all.push(authority::own_file(word, scope));
            } else if let Some(s) = authority::project(word, scope) {
                all.push(s);
            }
        }
        all
    }

    /// The files that turn `reach` off, as a person would name them.
    pub fn turned_off_by(&self, reach: Reach) -> Option<String> {
        let own = self.operator.get(reach) == Some(Standing::Off);
        let theirs = self.project.get(reach) == Some(Standing::Off);
        match (own, theirs) {
            (true, true) => Some(format!("{OWN_FILE} and {PROJECT_FILE}")),
            (true, false) => Some(OWN_FILE.to_owned()),
            (false, true) => Some(PROJECT_FILE.to_owned()),
            (false, false) => None,
        }
    }
}
