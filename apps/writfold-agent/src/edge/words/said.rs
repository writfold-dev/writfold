//! Shared types and thread-boundary channels for words under the prompt
//! (`/` skills and `@` files, #1686).
use crate::edge::{Input, Keys};
use crate::queue::Queue;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};
use writfold_harness_view::declared::Declared;
use writfold_harness_view::inert::Unseen;
use writfold_harness_view::list;
use writfold_harness_view::paths::{self, Found, Word};
use writfold_harness_view::words::{self, Known};

/// What goes from the input thread to the loop for `/` and `@` words and
/// prompt paste/draft diagnostics.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Said {
    /// The `@` word the list is for, each time it changes.
    Word(Option<Word>),
    /// A key that moves the focus of the `@` list.
    Move(list::Key),
    /// Enter or Tab on the `@` list: the loop answers with the row under the
    /// pick's number.
    Take(Word, u64),
    /// A typed name the walk has not reached.
    LookUp(String),
    /// Rows for the `@` list, from the names thread.
    Rows(Found),
    /// What the prompt sent next brings with it.
    Brought {
        paths: Vec<String>,
        unlooked: Vec<String>,
        places: Vec<(usize, usize)>,
        /// The skills to load, each once (#1669).
        skills: Vec<String>,
    },
    /// A pick found no row in time while the tree is walked.
    Still,
    /// The row that was in focus is gone: nothing was taken.
    Lost,
    /// Enter was pressed for a box that is gone, over a draft.
    Doubled,
    /// `ctrl+g` was pressed when the box may not have been there.
    Late,
    /// A ninth path was asked for.
    Full,
    /// A paste of so many bytes did not fit in the prompt.
    TooLong(usize),
    /// A paste held a NUL: it is not text, and none of it went in.
    NotText,
    /// A paste went in with so many characters that are drawn as text.
    Unseen(Unseen),
    /// A paste folded: its lines and characters.
    Folded((usize, usize)),
    /// A key deleted the folded paste of this number.
    Removed(usize),
    /// Enter on a draft of so many bytes, more than a prompt holds.
    Over(usize),
    /// Where the draft names its picked paths, each time that changes.
    Marks(Vec<(usize, usize)>),
    /// Where the draft's command, named skills, and paths are (#1669, #1686).
    Acts(Vec<(usize, usize)>),
    /// Enter or Tab on a skill that cannot be loaded, and why.
    Off(String),
    /// The list of skills under the word at the cursor.
    Skills(Option<words::Listing>),
}

/// The loop's answer to a file pick.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Answer {
    /// The path of the row in focus.
    Row(String),
    /// The walk has ended, and nothing holds the letters.
    Nothing,
    /// The row that was in focus is gone, and no other has it.
    Lost,
    /// The walk has not ended and there is no row yet (#1703).
    Listing,
}

#[derive(Debug, Default)]
struct Told {
    files: Arc<BTreeSet<String>>,
    complete: bool,
    looked: BTreeMap<String, Vec<String>>,
    answer: Option<(u64, Answer)>,
}

/// What the names thread and the loop tell the input thread for `@`.
#[derive(Debug, Default)]
pub struct AtHeld(Mutex<Told>);

impl AtHeld {
    fn told<T>(&self, then: impl FnOnce(&mut Told) -> T) -> T {
        then(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn walked(&self, files: Arc<BTreeSet<String>>, complete: bool) {
        self.told(|told| {
            told.files = files;
            told.complete = complete;
        });
    }

    pub fn looked(&self, name: String, files: Vec<String>) {
        self.told(|told| told.looked.insert(name, files));
    }

    /// The loop's answer to pick `asked`.
    pub fn answer(&self, asked: u64, answer: Answer) {
        self.told(|told| told.answer = Some((asked, answer)));
    }

    /// The answer to pick `asked`. One for an earlier pick is dropped.
    pub fn take_answer(&self, asked: u64) -> Option<Answer> {
        let held = self.told(|told| told.answer.take());
        held.filter(|(of, _)| *of == asked)
            .map(|(_, answer)| answer)
    }

    /// The files `letters` name, and whether nothing more can be found.
    pub(super) fn named(&self, letters: &str) -> (Vec<String>, bool) {
        let (files, complete) = self.told(|told| (told.files.clone(), told.complete));
        (paths::named(&files, letters), complete)
    }

    pub(super) fn found(&self, letters: &str) -> Option<Vec<String>> {
        self.told(|told| told.looked.get(letters).cloned())
    }
}

/// The skills of the session, as the loop told the input thread.
#[derive(Debug, Default)]
pub struct SkillsHeld(Mutex<Arc<Known>>);

impl SkillsHeld {
    pub fn tell(&self, declared: Declared) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(Known::of(declared));
    }

    pub fn known(&self) -> Arc<Known> {
        Arc::clone(&self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl Keys {
    /// A way for another thread to put an input before the loop.
    pub fn sender(&self) -> Queue<Input> {
        self.0.clone()
    }
}
