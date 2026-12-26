//! The skills named with `/` (#1669), on the input thread, which owns the
//! draft. What acts is decided by [`words::acts`], here and nowhere else:
//! the marks are told to the loop from it, and a prompt that is sent brings
//! what it finds then.
use super::{Input, Reader, at::Said, lists::listed};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::sync::{Arc, Mutex, PoisonError};
use writfold_harness_view::{
    declared::Declared,
    list::{self, Pick},
    words::{self, Acts, Known, Listing},
};

/// The skills of the session, as the loop told the input thread.
#[derive(Debug, Default)]
pub struct Held(Mutex<Arc<Known>>);

impl Held {
    pub fn tell(&self, declared: Declared) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Arc::new(Known::of(declared));
    }

    pub fn known(&self) -> Arc<Known> {
        Arc::clone(&self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Where the reader is with the skills.
#[derive(Debug, Default)]
pub(super) struct Naming {
    /// The list under the word at the cursor, as the loop was told of it.
    list: Option<Listing>,
    /// The places of what acts, as the loop was told of them.
    marked: Vec<(usize, usize)>,
    /// The bytes of the draft then: a list opens where something was typed,
    /// not where the cursor went.
    bytes: usize,
}

fn said(said: Said) -> Input {
    Input::File(said)
}

impl Reader {
    /// What the draft does when it is sent.
    pub(super) fn acts(&self) -> Acts {
        let folds = self.draft.folds();
        words::acts(self.draft.words(&folds), &self.shared.skills.known())
    }

    /// Whether what Enter would send is a prompt whatever it begins with: a
    /// paste, or a skill.
    pub(super) fn prompts(&self) -> bool {
        self.draft.leads_as_prompt() || self.acts().leads
    }

    /// Tell the loop of what acts, and of the list, when either changed.
    pub(super) fn say_skills(&mut self, out: &mut Vec<Input>) {
        let marked = self.acts().places();
        if marked != self.naming.marked {
            self.naming.marked.clone_from(&marked);
            out.push(said(Said::Acts(marked)));
        }
        let bytes = self.draft.text().len();
        let typed = bytes != std::mem::replace(&mut self.naming.bytes, bytes);
        let known = self.shared.skills.known();
        let folds = self.draft.folds();
        let was = self.naming.list.clone();
        let draft = self.draft.words(&folds);
        let list = words::listed(draft, self.draft.before().len(), &known)
            .filter(|(span, _)| typed || was.as_ref().is_some_and(|was| was.span.at == span.at))
            .and_then(|at| Listing::open(at, draft.letters(at.0), was.clone(), &known));
        if list != was {
            self.show_skills(list, out);
        }
    }

    fn show_skills(&mut self, list: Option<Listing>, out: &mut Vec<Input>) {
        self.naming.list.clone_from(&list);
        out.push(said(Said::Skills(list)));
    }

    /// A key the list of skills takes. A list with nothing to pick takes
    /// only the key that closes it.
    pub(super) fn skills_key(&mut self, key: &KeyEvent) -> Option<Vec<Input>> {
        let mut list = self.naming.list.clone()?;
        let known = self.shared.skills.known();
        let mut out = Vec::new();
        if key.code == KeyCode::Esc {
            // The list alone closes: what acts stays, and the next letter
            // opens it again.
            self.show_skills(None, &mut out);
            return Some(out);
        }
        match key.code {
            KeyCode::Tab | KeyCode::Enter if key.modifiers == KeyModifiers::NONE => {
                let id = match list.pick(&known)? {
                    Pick::Row(id) => id,
                    // Nothing goes: the text stays, and a line says why.
                    Pick::Off(why) => return Some(vec![said(Said::Off(why))]),
                };
                // Named to its end already: the key sends it.
                let acts = self.acts().names(list.span);
                if key.code == KeyCode::Enter && words::sends(&list.letters, &id, acts) {
                    return None;
                }
                self.draft.take_skill(list.span, &id);
                out.push(self.draft());
            }
            _ => match listed(key)? {
                list::Key::Enter => return None,
                moved if list.lists(&known.declared) => {
                    list.key(moved, &known);
                    self.show_skills(Some(list), &mut out);
                }
                _ => return None,
            },
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests;
