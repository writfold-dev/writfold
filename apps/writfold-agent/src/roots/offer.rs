//! A program under home that commands cannot see (#956): the operator is
//! asked once about the exact folder, and a yes is kept in their own state.
//!
//! Whether a folder is offered and whether it is bound are
//! `native::tool_root`'s, proved: nothing is bound without the yes for that
//! folder, and home, a folder that holds it or the work tree, and one that
//! holds a sign-in are never offered. The program found is looked at, never
//! run. A repository's file has no part in this: the answers live in
//! `~/.config/writfold/added-tool-roots`, each with the project it is for.
use super::{Roots, credentials, state_dir};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use writfold_core::native::tool_root::{Heard, binds, fit, hear, offers};
use writfold_harness::{id::CallId, question::Question};
use writfold_runtime::contain::holds_home;

/// Where sign-ins are kept under home: a folder in one, or holding one, is
/// never offered.
const SIGN_INS: [&str; 12] = [
    ".ssh",
    ".aws",
    ".gnupg",
    ".config",
    ".docker",
    ".kube",
    ".azure",
    ".codex",
    ".claude",
    ".mozilla",
    ".password-store",
    ".local/share/keyrings",
];
/// How many links a program is followed through.
const LINKS: usize = 8;

/// The session's tool roots, shared by the tools that run commands and the
/// policy that carries out the operator's answer.
#[derive(Clone, Debug, Default)]
pub struct Shared(Arc<Mutex<State>>);

#[derive(Debug, Default)]
struct State {
    roots: Roots,
    /// The home folder and the work tree.
    at: Option<(PathBuf, PathBuf)>,
    /// An operator is there to be asked.
    present: bool,
    /// What was said about a folder, this session and before. Asked and not
    /// yet answered counts as no.
    heard: BTreeMap<PathBuf, Heard>,
    /// What a call met, until the engine asks for it.
    met: BTreeMap<u64, Offer>,
    /// The questions that were put.
    put: Vec<Offer>,
}

#[derive(Clone, Debug)]
struct Offer {
    words: String,
    folders: Vec<PathBuf>,
}

/// What a refusal can say about a program commands cannot see.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Met {
    /// The operator is being asked to show these folders.
    Asking(Vec<PathBuf>),
    /// These folders could be named by a call, with the operator's approval.
    Hidden(Vec<PathBuf>),
    /// Nothing under home that may be shown.
    Nothing,
}

impl From<Roots> for Shared {
    fn from(roots: Roots) -> Self {
        let shared = Shared::default();
        shared.with(|state| state.roots = roots);
        shared
    }
}

impl Shared {
    fn with<T>(&self, then: impl FnOnce(&mut State) -> T) -> T {
        then(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Start with the declared roots, and add the folders the operator said
    /// yes to in this project.
    pub fn open(&self, roots: Roots, home: Option<PathBuf>, tree: &Path) {
        self.with(|state| {
            state.roots = roots;
            let Some(home) = home else { return };
            let tree = std::fs::canonicalize(tree).unwrap_or_else(|_| tree.to_owned());
            for folder in kept(&home, &tree) {
                let heard = hear(Heard::Nothing, true, true);
                state.heard.insert(folder.clone(), heard);
                if binds(fits(&folder, &home, &tree), heard) {
                    bind(&mut state.roots, folder);
                }
            }
            state.at = Some((home, tree));
        });
    }

    /// Whether there is an operator: with none nothing is asked or kept.
    pub fn present(&self, present: bool) {
        self.with(|state| state.present = present);
    }

    /// The roots as they are now.
    pub fn now(&self) -> Roots {
        self.with(|state| state.roots.clone())
    }

    /// `call` named `name`, which the sandbox does not have and `file` on
    /// the operator's path is.
    pub fn met(&self, call: CallId, name: &str, file: &Path) -> Met {
        self.with(|state| {
            let Some((home, tree)) = state.at.clone() else {
                return Met::Nothing;
            };
            let folders: Vec<PathBuf> = (folders(file, &home).into_iter())
                .filter(|f| !f.starts_with(&tree) && !state.roots.path.contains(f))
                .collect();
            if folders.is_empty() || !folders.iter().all(|f| fits(f, &home, &tree)) {
                return Met::Nothing;
            }
            let heard = |f: &PathBuf| state.heard.get(f).copied().unwrap_or(Heard::Nothing);
            if !(folders.iter()).all(|f| offers(state.present, true, heard(f))) {
                return Met::Hidden(folders);
            }
            let words = words(name, &folders, &home);
            if question(&words).flaw().is_some() {
                return Met::Hidden(folders);
            }
            let offer = Offer {
                words,
                folders: folders.clone(),
            };
            state.met.insert(call.0, offer);
            Met::Asking(folders)
        })
    }

    /// The question `call` leaves for the operator, once per folder.
    pub fn ask_about(&self, call: CallId) -> Option<Question> {
        self.with(|state| {
            let offer = state.met.remove(&call.0)?;
            if (offer.folders.iter()).any(|f| state.heard.contains_key(f)) {
                return None;
            }
            for folder in &offer.folders {
                let no = hear(Heard::Nothing, true, false);
                state.heard.insert(folder.clone(), no);
            }
            let question = question(&offer.words);
            state.put.push(offer);
            Some(question)
        })
    }

    /// Carry out the answer to the question worded `about`, and say what was
    /// done; none when it is no question of this kind.
    pub fn answer(&self, about: &str, label: &str) -> Option<String> {
        self.with(|state| {
            let offer = state.put.iter().find(|offer| offer.words == about)?.clone();
            let (home, tree) = state.at.clone()?;
            let yes = label == "Yes";
            let mut shown = Vec::new();
            for folder in offer.folders {
                let before = state.heard.get(&folder).copied();
                let heard = hear(before.unwrap_or(Heard::Nothing), true, yes);
                state.heard.insert(folder.clone(), heard);
                if binds(fits(&folder, &home, &tree), heard) {
                    shown.push(folder);
                }
            }
            if shown.is_empty() {
                return Some("nothing was added; commands see what they saw".to_owned());
            }
            let saved = keep(&home, &tree, &shown);
            let named = named(&shown, &home);
            for folder in shown {
                bind(&mut state.roots, folder);
            }
            Some(match saved {
                Ok(()) => format!("commands now see {named}, read-only; kept for this project"),
                Err(why) => {
                    format!("commands see {named} for this session; it could not be kept: {why}")
                }
            })
        })
    }
}

/// Whether `folder` may be shown: it has a plain name, and the kernel's
/// three facts.
fn fits(folder: &Path, home: &Path, tree: &Path) -> bool {
    let plain = folder
        .to_str()
        .is_some_and(|s| !s.contains(char::is_control));
    let real = |p: PathBuf| std::fs::canonicalize(&p).unwrap_or(p);
    let in_place = SIGN_INS.iter().any(|place| {
        let place = real(home.join(place));
        folder.starts_with(&place) || place.starts_with(folder)
    });
    let sign_in = in_place || !credentials(folder).is_ok_and(|found| found.is_empty());
    plain
        && fit(
            holds_home(folder, Some(home)),
            tree.starts_with(folder),
            sign_in,
        )
}

/// The folders under home that hold `file` and what it links to.
fn folders(file: &Path, home: &Path) -> Vec<PathBuf> {
    let home = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_owned());
    let (mut found, mut at) = (Vec::new(), file.to_owned());
    for _ in 0..LINKS {
        let Some(parent) = at.parent() else { break };
        let Ok(folder) = std::fs::canonicalize(parent) else {
            break;
        };
        if folder.starts_with(&home) && !found.contains(&folder) {
            found.push(folder.clone());
        }
        match std::fs::read_link(&at) {
            Ok(to) => at = folder.join(to),
            Err(_) => break,
        }
    }
    found
}

fn bind(roots: &mut Roots, folder: PathBuf) {
    if roots.path.contains(&folder) {
        return;
    }
    // `fits` saw every entry and found no credential file.
    roots.bind.push(folder.clone());
    roots.path.push(folder);
}

/// A folder as the operator reads it.
pub fn shown(folder: &Path, home: &Path) -> String {
    let home = std::fs::canonicalize(home).unwrap_or_else(|_| home.to_owned());
    match folder.strip_prefix(&home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => folder.display().to_string(),
    }
}

fn named(folders: &[PathBuf], home: &Path) -> String {
    let all: Vec<String> = folders.iter().map(|f| shown(f, home)).collect();
    all.join(" and ")
}

fn words(name: &str, folders: &[PathBuf], home: &Path) -> String {
    let ask = "to commands (read-only) from now on?";
    match folders {
        [one] => format!(
            "{name} is installed at {}, which commands cannot see. Show that folder {ask}",
            shown(one, home)
        ),
        [first, rest @ ..] => format!(
            "{name} is installed at {}, a link into {}; commands cannot see either. Show these folders {ask}",
            shown(first, home),
            named(rest, home)
        ),
        [] => String::new(),
    }
}

fn question(words: &str) -> Question {
    let option = |label: &str, says: &str| (label.to_owned(), says.to_owned());
    Question {
        text: words.to_owned(),
        options: vec![
            option("Yes", "add it to my settings, for this project"),
            option("No", "not now"),
        ],
        many: false,
        typed: false,
        grant: true,
    }
}

fn file(home: &Path) -> PathBuf {
    state_dir(home).join("added-tool-roots")
}

/// The folders said yes to in `tree`: one `tree<TAB>folder` a line, and only
/// a folder that still is what its line names.
fn kept(home: &Path, tree: &Path) -> Vec<PathBuf> {
    let text = std::fs::read_to_string(file(home)).unwrap_or_default();
    (text.lines())
        .filter_map(|line| line.split_once('\t'))
        .filter(|(of, _)| Path::new(of) == tree)
        .map(|(_, folder)| PathBuf::from(folder))
        .filter(|folder| std::fs::canonicalize(folder).is_ok_and(|real| real == *folder))
        .collect()
}

/// One line of the file is one answer, so a path with a control character in
/// it is not written.
fn keep(home: &Path, tree: &Path, folders: &[PathBuf]) -> std::io::Result<()> {
    let split = |path: &Path| path.to_string_lossy().chars().any(char::is_control);
    if split(tree) || folders.iter().any(|folder| split(folder)) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "a path has a control character",
        ));
    }
    std::fs::create_dir_all(state_dir(home))?;
    let mut out = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file(home))?;
    for folder in folders {
        writeln!(out, "{}\t{}", tree.display(), folder.display())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
