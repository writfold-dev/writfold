//! The names of the work tree's files for the `@` list (#1043), on a thread
//! of their own: a letter is answered from the names held, the walk runs
//! beside it, and neither the input thread nor the loop reads a folder.
use crate::edge::{Input, pick::Shared, words::Said};
use crate::queue::Queue;
use crate::tools::search::walk::{self, Bounds};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use writfold_harness::intake::Class;
use writfold_harness_view::paths::{self, Found};

mod folder;

/// How old the names may be when a list opens before they are walked again.
const OLD: Duration = Duration::from_secs(30);

enum Ask {
    /// Rows for these letters; `opened` when the list just opened.
    Rows {
        letters: String,
        opened: bool,
    },
    LookUp(String),
    /// A call was released: files may have come and gone.
    Changed,
    Walked(walk::Walked),
}

/// The loop's end of the names thread.
pub struct Names(mpsc::Sender<Ask>);

impl Names {
    pub fn rows(&self, letters: String, opened: bool) {
        // A thread that ended answers no list; nothing else waits on it.
        drop(self.0.send(Ask::Rows { letters, opened }));
    }

    pub fn look_up(&self, name: String) {
        drop(self.0.send(Ask::LookUp(name)));
    }

    pub fn changed(&self) {
        drop(self.0.send(Ask::Changed));
    }
}

struct Held {
    tree: PathBuf,
    to: Queue<Input>,
    shared: Arc<Shared>,
    back: mpsc::Sender<Ask>,
    files: Arc<BTreeSet<String>>,
    walking: bool,
    /// When the last walk ended, unless a call was released since.
    fresh: Option<Instant>,
    letters: String,
}

impl Held {
    fn walk(&mut self) {
        if self.walking {
            return;
        }
        self.walking = true;
        let (tree, back) = (self.tree.clone(), self.back.clone());
        writfold_runtime::threads::spawn(move || {
            let stop = AtomicBool::new(false);
            let walked = walk::files(&tree, &tree, None, &Bounds::standard(&stop));
            drop(back.send(Ask::Walked(walked)));
        });
    }

    fn answer(&self) {
        // Inside a folder, what it holds; when nothing there matches, the
        // letters are looked for in the whole tree.
        let inside = (self.letters.rsplit_once('/'))
            .filter(|(folder, _)| paths::inside(folder))
            .and_then(|(folder, rest)| {
                let (rows, all) = folder::rows(&self.tree, folder, rest)?;
                (all > 0 || rest.is_empty()).then(|| (format!("{folder}/"), rows, all))
            });
        let (folder, rows, all) = inside.unwrap_or_else(|| {
            let (rows, all) = paths::matching(self.files.iter(), &self.letters);
            (String::new(), rows, all)
        });
        let found = Found {
            letters: self.letters.clone(),
            folder,
            paths: rows,
            all,
            listing: self.walking && (self.files.is_empty() || all == 0),
        };
        // A closed queue: the loop has gone.
        drop(
            self.to
                .send(Class::Lossless, Input::File(Said::Rows(found))),
        );
    }

    fn take(&mut self, ask: Ask) {
        match ask {
            Ask::Rows { letters, opened } => {
                self.letters = letters;
                if opened && self.fresh.is_none_or(|at| at.elapsed() > OLD) {
                    self.walk();
                }
                // Before the first walk ends there is nothing to say yet.
                self.answer();
            }
            Ask::LookUp(name) => {
                let found = folder::named(&self.tree, &name);
                self.shared.at.looked(name, found.into_iter().collect());
            }
            Ask::Changed => self.fresh = None,
            Ask::Walked(walked) => {
                self.walking = false;
                self.fresh = Some(Instant::now());
                let complete = walked.cut.is_none();
                self.files = Arc::new(folder::with_folders(walked.files));
                self.shared.at.walked(self.files.clone(), complete);
                self.answer();
            }
        }
    }
}

/// Start the thread. Nothing is walked until a list opens.
pub fn start(tree: PathBuf, to: Queue<Input>, shared: Arc<Shared>) -> Names {
    let (ask, asked) = mpsc::channel();
    let mut held = Held {
        tree,
        to,
        shared,
        back: ask.clone(),
        files: Arc::default(),
        walking: false,
        fresh: None,
        letters: String::new(),
    };
    writfold_runtime::threads::spawn(move || {
        while let Ok(ask) = asked.recv() {
            held.take(ask);
        }
    });
    Names(ask)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_typed_while_the_list_is_open_walk_the_tree_once() {
        let to = Queue::new(64);
        let (back, walked) = mpsc::channel();
        let mut held = Held {
            tree: PathBuf::from("/nowhere"),
            to,
            shared: Arc::default(),
            back,
            files: Arc::default(),
            walking: false,
            fresh: None,
            letters: String::new(),
        };
        for (at, letters) in ["r", "re", "ret", "retr", "retry", "retry."]
            .into_iter()
            .enumerate()
        {
            held.take(Ask::Rows {
                letters: letters.to_owned(),
                opened: at == 0,
            });
        }
        assert!(walked.recv().is_ok(), "the walk ends");
        drop(held);
        assert!(walked.recv().is_err(), "there was only one");
    }

    /// A letter is answered while the first walk still runs: the thread
    /// that answers never walks.
    #[test]
    fn a_letter_is_answered_while_the_walk_runs() {
        let to = Queue::new(8);
        let rows = to.clone();
        let (back, _walked) = mpsc::channel();
        let mut held = Held {
            tree: PathBuf::from("/nowhere"),
            to,
            shared: Arc::default(),
            back,
            files: Arc::default(),
            walking: true,
            fresh: None,
            letters: String::new(),
        };
        held.take(Ask::Rows {
            letters: "a".to_owned(),
            opened: true,
        });
        let found = Found {
            letters: "a".to_owned(),
            listing: true,
            ..Found::default()
        };
        assert_eq!(rows.recv(), Some(Input::File(Said::Rows(found))));
    }

    /// #1703: the names held have no such file, and the walk that runs may
    /// find one.
    #[test]
    fn no_row_before_the_walk_ends_is_said_to_be_listing() {
        let to = Queue::new(8);
        let rows = to.clone();
        let (back, _walked) = mpsc::channel();
        let mut held = Held {
            tree: PathBuf::from("/nowhere"),
            to,
            shared: Arc::default(),
            back,
            files: Arc::new(["a.rs".to_owned()].into()),
            walking: true,
            fresh: None,
            letters: String::new(),
        };
        let mut said = |letters: &str| {
            held.take(Ask::Rows {
                letters: letters.to_owned(),
                opened: false,
            });
            match rows.recv() {
                Some(Input::File(Said::Rows(found))) => Some((found.all, found.listing)),
                _ => None,
            }
        };
        assert_eq!(said("a"), Some((1, false)));
        assert_eq!(said("b"), Some((0, true)));
    }
}
