//! The single edge module for words under the prompt (`/` skills and `@`
//! files, #1686, #1687, #1796): one list state, one key handler, and one
//! source of truth (`words::acts`, `words::listed_word`, `words::enter`).
//!
//! Runs synchronously on the owner thread with zero cross-thread waits or
//! mutexes. Esc closure is the list's own state (`shut`), never the draft's.
mod said;
pub use said::{Answer, Said};

use super::{Input, Reader, lists::listed, pick::Local};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use writfold_harness_view::list::{self, Pick};
use writfold_harness_view::paths::{self, Picked, Typed, Word};
use writfold_harness_view::words::{self, Acts, Enter, Listing, Rows, Trigger, WordKey};

fn emit(said: Said) -> Input {
    Input::File(said)
}

/// Unified list state on the owner thread for both `@` files and `/` skills.
#[derive(Debug, Default)]
pub(super) struct State {
    /// The `@` word last sent to the file list.
    said: Option<Word>,
    /// The `@` word Esc closed: forgotten once the word changes or cursor leaves.
    shut_at: Option<Word>,
    /// Where the draft's picked paths stand.
    marked_paths: Vec<(usize, usize)>,
    /// Pending `@` pick `(word, is_enter)`.
    picking: Option<(Word, bool)>,
    /// Monotonic pick sequence number.
    asked: u64,
    /// Typed `@` names being looked up while the tree walks.
    looking: Vec<Word>,
    /// Active `/` skill list.
    skills: Option<Listing>,
    /// Where all acting words stand (`words::acts`).
    marked_acts: Vec<(usize, usize)>,
    /// Last draft byte length (skill list opens on typing, not cursor motion).
    bytes: usize,
}

impl Reader {
    /// What the draft does when it is sent (`words::acts` for both triggers).
    pub(super) fn acts(&self, local: &Local) -> Acts {
        let folds = self.draft.folds();
        let taken = self.draft.taken();
        words::acts(self.draft.words(&folds, &taken), &local.skills)
    }

    /// Whether what Enter would send is a prompt whatever it begins with.
    pub(super) fn prompts(&self, local: &Local) -> bool {
        self.draft.leads_as_prompt() || self.acts(local).leads
    }

    /// Whether a file pick is currently waiting for rows from the names thread.
    pub fn waits_for_pick(&self) -> bool {
        self.words.picking.is_some()
    }

    /// The `@` word the file list is currently open for (ignoring a word Esc
    /// closed, and clearing `shut_at` once the word changes or cursor leaves).
    fn listed_at(&mut self, local: &Local) -> Option<Word> {
        let folds = self.draft.folds();
        let taken = self.draft.taken();
        let draft = self.draft.words(&folds, &taken);
        let cursor = self.draft.before().len();
        let (span, _) = words::listed_word(draft, cursor, &local.skills, None)
            .filter(|(span, _)| span.trigger == Trigger::At)?;
        let word = Word {
            at: span.at,
            letters: draft.letters(span).to_owned(),
        };
        if self.words.shut_at.as_ref() == Some(&word) {
            return None;
        }
        self.words.shut_at = None;
        Some(word)
    }

    /// Emit acting-word spans and open lists (`/` and `@`) whenever changed.
    pub(super) fn say_word(&mut self, local: &Local, out: &mut Vec<Input>) {
        let acts = self.acts(local);
        let path_places: Vec<(usize, usize)> =
            acts.paths.iter().map(|one| one.span.range()).collect();
        if path_places != self.words.marked_paths {
            self.words.marked_paths.clone_from(&path_places);
            out.push(emit(Said::Marks(path_places)));
        }
        let act_places = acts.places();
        if act_places != self.words.marked_acts {
            self.words.marked_acts.clone_from(&act_places);
            out.push(emit(Said::Acts(act_places)));
        }
        let word = self.listed_at(local);
        if word.is_none() && self.draft.word().is_none() {
            self.words.shut_at = None;
        }
        if word != self.words.said {
            self.words.said.clone_from(&word);
            out.push(emit(Said::Word(word)));
        }
        self.say_skills(local, out);
    }

    fn say_skills(&mut self, local: &Local, out: &mut Vec<Input>) {
        let bytes = self.draft.text().len();
        let typed = bytes != std::mem::replace(&mut self.words.bytes, bytes);
        let folds = self.draft.folds();
        let taken = self.draft.taken();
        let was = self.words.skills.clone();
        let draft = self.draft.words(&folds, &taken);
        let list = words::listed(draft, self.draft.before().len(), &local.skills)
            .filter(|(span, _)| typed || was.as_ref().is_some_and(|was| was.span.at == span.at))
            .and_then(|at| Listing::open(at, draft.letters(at.0), was.clone(), &local.skills));
        if list != was {
            self.show_skills(list, out);
        }
    }

    fn show_skills(&mut self, list: Option<Listing>, out: &mut Vec<Input>) {
        self.words.skills.clone_from(&list);
        out.push(emit(Said::Skills(list)));
    }

    /// A key for the active `/` skill list.
    pub(super) fn skills_key(&mut self, key: &KeyEvent, local: &Local) -> Option<Vec<Input>> {
        let mut list = self.words.skills.clone()?;
        let mut out = Vec::new();
        if key.code == KeyCode::Esc {
            self.show_skills(None, &mut out);
            return Some(out);
        }
        match key.code {
            KeyCode::Tab | KeyCode::Enter if key.modifiers == KeyModifiers::NONE => {
                let id = match list.pick(&local.skills)? {
                    Pick::Row(id) => id,
                    Pick::Off(why) => return Some(vec![emit(Said::Off(why))]),
                };
                let wk = WordKey {
                    at: list.span.at,
                    letters: &list.letters,
                    rev: 0,
                };
                let acts = self.acts(local).names(list.span);
                let named = acts.then_some(list.letters.as_str());
                let ids = [id.as_str()];
                let rows = Rows {
                    word: wk,
                    ids: &ids,
                    finished: true,
                };
                if key.code == KeyCode::Enter
                    && words::enter(wk, named, Some((wk, id.as_str())), None, rows) == Enter::Send
                {
                    return None;
                }
                self.draft.take_skill(list.span, &id);
                out.push(self.draft(local));
            }
            _ => match listed(key)? {
                list::Key::Enter => return None,
                moved if list.lists(&local.skills.declared) => {
                    list.key(moved, &local.skills);
                    self.show_skills(Some(list), &mut out);
                }
                _ => return None,
            },
        }
        Some(out)
    }

    /// A key for the active `@` file list. A space ends a typed `@` word even
    /// if Esc closed its list, so Esc changes nothing that acts (#1686).
    pub(super) fn files_key(&mut self, key: &KeyEvent, local: &Local) -> Option<Vec<Input>> {
        self.settle(local);
        if key.code == KeyCode::Char(' ')
            && let Some(word) = self.draft.word()
        {
            return self.end_word(&word, local).map(|name| {
                self.draft.key(*key);
                vec![emit(Said::LookUp(name)), self.draft(local)]
            });
        }
        let word = self.listed_at(local)?;
        match key.code {
            KeyCode::Esc => {
                self.words.shut_at = Some(word);
                Some(Vec::new())
            }
            KeyCode::Tab | KeyCode::Enter if key.modifiers == KeyModifiers::NONE => {
                if self.draft.full() {
                    return Some(vec![emit(Said::Full)]);
                }
                let enter = key.code == KeyCode::Enter;
                self.words.picking = Some((word.clone(), enter));
                self.words.asked = self.words.asked.wrapping_add(1);
                Some(vec![emit(Said::Take(word, self.words.asked))])
            }
            _ => match listed(key)? {
                list::Key::Enter => None,
                key => Some(vec![emit(Said::Move(key))]),
            },
        }
    }

    /// Apply the owner's answer to a pending `@` file pick.
    pub fn answered(&mut self, path: Option<String>, local: &Local) -> Vec<Input> {
        let Some((word, enter)) = self.words.picking.take() else {
            return Vec::new();
        };
        let mut out = match path {
            Some(path)
                if enter && words::sends(&word.letters, &path, self.draft.by_keys(&word)) =>
            {
                self.draft.typed(&word, Picked::taken(&path));
                self.send(local)
            }
            Some(path) if self.draft.stands(&word) => {
                match !enter && path.ends_with('/') {
                    true => self.draft.go_into(&word, &path),
                    false => self.draft.take(&word, Picked::taken(&path)),
                }
                vec![self.draft(local)]
            }
            Some(_) => Vec::new(),
            None if enter => self.send(local),
            None => Vec::new(),
        };
        self.say_word(local, &mut out);
        out
    }

    /// Give up on a pick that timed out or whose row vanished.
    pub fn unanswered(&mut self) {
        self.words.picking = None;
    }

    /// The prompt goes, after what it brings.
    pub(super) fn submit(&mut self, local: &Local) -> Vec<Input> {
        if self.draft.text().trim().is_empty() {
            return Vec::new();
        }
        if let Some(bytes) = self.draft.over() {
            return vec![emit(Said::Over(bytes))];
        }
        let prompt = self.prompts(local);
        let text = self.draft.sent().0.to_owned();
        let brought = self.brought(local);
        if prompt {
            self.recall.note_prompt(&text);
        }
        self.recall.remember(&text);
        self.draft.clear();
        self.words.shut_at = None;
        let sent_as = match prompt {
            true => Input::Prompt,
            false => Input::Submit,
        };
        brought.into_iter().chain([sent_as(text)]).collect()
    }

    /// Enter: what is sent, then the draft as it is left.
    pub(super) fn send(&mut self, local: &Local) -> Vec<Input> {
        let sent = self.submit(local);
        let draft = self.draft(local);
        match self.draft.over() {
            Some(_) => std::iter::once(draft).chain(sent).collect(),
            None => sent.into_iter().chain([draft]).collect(),
        }
    }

    /// A typed `@` word ends: becomes a path when it names one file.
    fn end_word(&mut self, word: &Word, local: &Local) -> Option<String> {
        let (names, complete) = local.named(&word.letters);
        let facts = Typed {
            by_keys: self.draft.by_keys(word),
            open: true,
            letters: &word.letters,
            names: &names,
        };
        if let Some(picked) = Picked::typed(facts) {
            self.draft.typed(word, picked);
            return None;
        }
        let ask = names.is_empty() && !complete && facts.by_keys && paths::inside(&word.letters);
        ask.then(|| {
            self.words.looking.push(word.clone());
            word.letters.clone()
        })
    }

    /// Lookups that answered become paths, where the word still stands.
    fn settle(&mut self, local: &Local) {
        let waiting = std::mem::take(&mut self.words.looking);
        for word in waiting {
            let Some(names) = local.found(&word.letters) else {
                self.words.looking.push(word);
                continue;
            };
            let facts = Typed {
                by_keys: true,
                open: true,
                letters: &word.letters,
                names: &names,
            };
            if let Some(picked) = Picked::typed(facts).filter(|_| self.draft.stands(&word)) {
                self.draft.typed(&word, picked);
            }
        }
    }

    /// What the prompt being sent brings with it, computed from `words::acts`
    /// for both `/` skills and `@` paths (#1686).
    pub(super) fn brought(&mut self, local: &Local) -> Option<Input> {
        self.settle(local);
        if let Some(word) = self.draft.word() {
            self.end_word(&word, local);
        }
        let looking = std::mem::take(&mut self.words.looking);
        let unlooked: Vec<String> = (looking.into_iter())
            .filter(|word| self.draft.stands(word))
            .map(|word| word.letters)
            .collect();
        let cut = self.draft.sent().1;
        let acts = self.acts(local);
        let paths = acts.file_paths();
        let skills = acts.ids();
        let places = (acts.places().into_iter())
            .map(|(a, b)| (a.saturating_sub(cut), b.saturating_sub(cut)))
            .collect();
        let blocks = crate::editor::draft_blocks(&self.draft);
        let some =
            !paths.is_empty() || !unlooked.is_empty() || !skills.is_empty() || !blocks.is_empty();
        some.then_some(emit(Said::Brought {
            paths,
            unlooked,
            places,
            skills,
            blocks,
        }))
    }
}

#[cfg(test)]
mod tests;
