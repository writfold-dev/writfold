//! The keys of the file list under `@` (#1043), on the input thread, which
//! owns the draft and reads no folder. A pick crosses two threads: the key
//! goes to the loop with the word, the loop answers with the row's path, and
//! no key is read in between, so what is typed meanwhile stands after it.
//! A name typed in full is checked against the names already held; one the
//! walk has not reached is looked up elsewhere and no key waits for it.
use super::{Input, KEPT, Reader, lists::listed};
use crate::queue::Queue;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use writfold_harness_view::inert::Unseen;
use writfold_harness_view::list;
use writfold_harness_view::paths::{self, Found, Picked, Typed, Word};
use writfold_harness_view::words;

/// What goes to the loop.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Said {
    /// The `@` word the list is for, each time it changes.
    Word(Option<Word>),
    /// A key that moves the focus.
    Move(list::Key),
    /// Enter or Tab on the list: the loop answers with the row, under the
    /// pick's number.
    Take(Word, u64),
    /// A typed name the walk has not reached.
    LookUp(String),
    /// Rows for the list, from the names thread.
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
    /// Where the draft's command and its named skills are (#1669).
    Acts(Vec<(usize, usize)>),
    /// Enter or Tab on a skill that cannot be loaded, and why.
    Off(String),
    /// The list of skills under the word at the cursor.
    Skills(Option<words::Listing>),
}

fn said(said: Said) -> Input {
    Input::File(said)
}

#[derive(Debug, Default)]
struct Told {
    /// The files the walk found, and whether it saw them all.
    files: Arc<BTreeSet<String>>,
    complete: bool,
    /// Names looked up one by one, and the files each names.
    looked: BTreeMap<String, Vec<String>>,
    /// The loop's answer to a pick, with the number of the pick it is for.
    answer: Option<(u64, Answer)>,
}

/// The loop's answer to a pick.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Answer {
    /// The path of the row in focus.
    Row(String),
    /// The walk has ended, and nothing holds the letters.
    Nothing,
    /// The row that was in focus is gone, and no other has it.
    Lost,
    /// The walk has not ended and there is no row yet: another answer comes
    /// when there is (#1703).
    Listing,
}

/// How long a pick waits for the first row while the tree is walked.
const ROWS: Duration = Duration::from_millis(200);

/// What the names thread and the loop tell the input thread.
#[derive(Debug, Default)]
pub struct Held(Mutex<Told>);

impl Held {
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

    /// The answer to pick `asked`. One for an earlier pick, which the reader
    /// gave up on, is dropped.
    pub fn take_answer(&self, asked: u64) -> Option<Answer> {
        let held = self.told(|told| told.answer.take());
        held.filter(|(of, _)| *of == asked)
            .map(|(_, answer)| answer)
    }

    /// The files `letters` name, and whether nothing more can be found.
    fn named(&self, letters: &str) -> (Vec<String>, bool) {
        let (files, complete) = self.told(|told| (told.files.clone(), told.complete));
        (paths::named(&files, letters), complete)
    }

    fn found(&self, letters: &str) -> Option<Vec<String>> {
        self.told(|told| told.looked.get(letters).cloned())
    }
}

impl super::Keys {
    /// A way for another thread to put an input before the loop.
    pub fn sender(&self) -> Queue<Input> {
        self.0.clone()
    }
}

/// Wait for the loop's answer to a pick, reading no key meanwhile. While the
/// tree is walked a row may still come; when none does in time, nothing is
/// taken or sent, and the operator is told.
pub(super) fn answer(state: &mut Reader) -> Vec<Input> {
    let began = Instant::now();
    let (mut until, mut listing) = (began + KEPT, false);
    while Instant::now() < until {
        match state.shared.at.take_answer(state.listing.asked) {
            Some(Answer::Listing) => (until, listing) = (began + ROWS, true),
            Some(Answer::Row(path)) => return state.answered(Some(path)),
            Some(Answer::Nothing) => return state.answered(None),
            Some(Answer::Lost) => {
                state.unanswered();
                return vec![said(Said::Lost)];
            }
            None => std::thread::sleep(Duration::from_millis(1)),
        }
    }
    state.unanswered();
    listing.then(|| said(Said::Still)).into_iter().collect()
}

/// Where the reader is with the list.
#[derive(Debug, Default)]
pub(super) struct Listing {
    /// The word as the loop was last told of it.
    said: Option<Word>,
    /// The paths' places as the loop was last told of them.
    marked: Vec<(usize, usize)>,
    /// The word a pick waits on, and whether Enter asked for it.
    picking: Option<(Word, bool)>,
    /// The picks asked for, which numbers them.
    asked: u64,
    /// Typed names being looked up.
    looking: Vec<Word>,
}

impl Reader {
    fn listed_word(&self) -> Option<Word> {
        let command = self.draft.text().starts_with('/') && !self.prompts();
        self.draft.word().filter(|_| !command)
    }

    /// Whether a pick waits for the loop: no key is read until it answers.
    pub fn waits_for_pick(&self) -> bool {
        self.listing.picking.is_some()
    }

    /// Tell the loop of the word, and of where the paths stand, when either
    /// changed.
    pub(super) fn say_word(&mut self, out: &mut Vec<Input>) {
        let marked = self.draft.places();
        if marked != self.listing.marked {
            self.listing.marked.clone_from(&marked);
            out.push(said(Said::Marks(marked)));
        }
        let word = self.listed_word();
        if word != self.listing.said {
            self.listing.said.clone_from(&word);
            out.push(said(Said::Word(word)));
        }
        self.say_skills(out);
    }

    /// A key the file list takes. A space is noted and left to the editor.
    pub(super) fn files_key(&mut self, key: &KeyEvent) -> Option<Vec<Input>> {
        self.settle();
        let word = self.listed_word()?;
        match key.code {
            KeyCode::Char(' ') => {
                let looked = self.end_word(&word);
                looked.map(|name| {
                    self.draft.key(*key);
                    vec![said(Said::LookUp(name)), self.draft()]
                })
            }
            KeyCode::Esc => {
                self.draft.close(&word);
                Some(Vec::new())
            }
            KeyCode::Tab | KeyCode::Enter if key.modifiers == KeyModifiers::NONE => {
                if self.draft.full() {
                    return Some(vec![said(Said::Full)]);
                }
                let enter = key.code == KeyCode::Enter;
                self.listing.picking = Some((word.clone(), enter));
                self.listing.asked = self.listing.asked.wrapping_add(1);
                Some(vec![said(Said::Take(word, self.listing.asked))])
            }
            _ => match listed(key)? {
                list::Key::Enter => None,
                key => Some(vec![said(Said::Move(key))]),
            },
        }
    }

    /// The loop's answer to a pick.
    pub fn answered(&mut self, path: Option<String>) -> Vec<Input> {
        let Some((word, enter)) = self.listing.picking.take() else {
            return Vec::new();
        };
        let mut out = match path {
            // Typed to its end already: the key sends it.
            Some(path)
                if enter && words::sends(&word.letters, &path, self.draft.by_keys(&word)) =>
            {
                self.draft.typed(&word, Picked::taken(&path));
                self.send()
            }
            Some(path) if self.draft.stands(&word) => {
                match !enter && path.ends_with('/') {
                    true => self.draft.go_into(&word, &path),
                    false => self.draft.take(&word, Picked::taken(&path)),
                }
                vec![self.draft()]
            }
            Some(_) => Vec::new(),
            // No row: Enter sends what is typed.
            None if enter => self.send(),
            None => Vec::new(),
        };
        self.say_word(&mut out);
        out
    }

    /// Give up on a pick the loop did not answer.
    pub fn unanswered(&mut self) {
        self.listing.picking = None;
    }

    /// The prompt goes, after what it brings.
    pub(super) fn submit(&mut self) -> Vec<Input> {
        if self.draft.text().trim().is_empty() {
            return Vec::new();
        }
        // What was brought back may be more than is sent; it stands.
        if let Some(bytes) = self.draft.over() {
            return vec![said(Said::Over(bytes))];
        }
        // Decided here, where the blocks are: a prompt, or a line that may
        // be a command.
        let prompt = self.prompts();
        let text = self.draft.sent().0.to_owned();
        let brought = self.brought();
        if prompt {
            self.recall.note_prompt(&text);
        }
        self.recall.remember(&text);
        self.draft.clear();
        let sent_as = match prompt {
            true => Input::Prompt,
            false => Input::Submit,
        };
        brought.into_iter().chain([sent_as(text)]).collect()
    }

    /// Enter: what is sent, then the draft as it is left. A draft that was
    /// too much to send stands, and why is said after it.
    pub(super) fn send(&mut self) -> Vec<Input> {
        let sent = self.submit();
        let draft = self.draft();
        match self.draft.over() {
            Some(_) => std::iter::once(draft).chain(sent).collect(),
            None => sent.into_iter().chain([draft]).collect(),
        }
    }

    /// A typed word ends: it is a path when it names one file. The name to
    /// look up, when the walk has not said.
    fn end_word(&mut self, word: &Word) -> Option<String> {
        let (names, complete) = self.shared.at.named(&word.letters);
        let facts = Typed {
            by_keys: self.draft.by_keys(word),
            open: !self.draft.closed(word),
            letters: &word.letters,
            names: &names,
        };
        if let Some(picked) = Picked::typed(facts) {
            self.draft.typed(word, picked);
            return None;
        }
        let ask = names.is_empty()
            && !complete
            && facts.by_keys
            && facts.open
            && paths::inside(&word.letters);
        ask.then(|| {
            self.listing.looking.push(word.clone());
            word.letters.clone()
        })
    }

    /// Lookups that answered become paths, where the word still stands.
    fn settle(&mut self) {
        let waiting = std::mem::take(&mut self.listing.looking);
        for word in waiting {
            let Some(names) = self.shared.at.found(&word.letters) else {
                self.listing.looking.push(word);
                continue;
            };
            let facts = Typed {
                by_keys: true,
                open: !self.draft.closed(&word),
                letters: &word.letters,
                names: &names,
            };
            if let Some(picked) = Picked::typed(facts).filter(|_| self.draft.stands(&word)) {
                self.draft.typed(&word, picked);
            }
        }
    }

    /// What the prompt being sent brings with it, if anything.
    pub(super) fn brought(&mut self) -> Option<Input> {
        self.settle();
        if let Some(word) = self.listed_word() {
            self.end_word(&word);
        }
        let looking = std::mem::take(&mut self.listing.looking);
        let unlooked: Vec<String> = (looking.into_iter())
            .filter(|word| self.draft.stands(word))
            .map(|word| word.letters)
            .collect();
        let paths = self.draft.paths();
        // The prompt is sent trimmed: the places are of what is sent.
        let cut = self.draft.sent().1;
        let acts = self.acts();
        let skills = acts.ids();
        let named = acts.named.into_iter().map(|one| one.span.range());
        let mut places: Vec<(usize, usize)> =
            (self.draft.places().into_iter()).chain(named).collect();
        places.sort_unstable();
        let places = (places.into_iter())
            .map(|(a, b)| (a.saturating_sub(cut), b.saturating_sub(cut)))
            .collect();
        let some = !paths.is_empty() || !unlooked.is_empty() || !skills.is_empty();
        some.then_some(said(Said::Brought {
            paths,
            unlooked,
            places,
            skills,
        }))
    }
}

#[cfg(test)]
mod tests;
