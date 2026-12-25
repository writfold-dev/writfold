//! The keys of the lists under the prompt (#847), on the input thread: the
//! commands, the effort slider and the prompts to rewind to.
use super::{Input, Reader, Rewind};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use writfold_harness_view::list;

/// A key of a list under the prompt. Letters are text there, never keys.
pub(super) fn listed(key: &KeyEvent) -> Option<list::Key> {
    match key.code {
        _ if !key.modifiers.is_empty() => None,
        KeyCode::Up => Some(list::Key::Up),
        KeyCode::Down => Some(list::Key::Down),
        KeyCode::PageUp => Some(list::Key::PageUp),
        KeyCode::PageDown => Some(list::Key::PageDown),
        KeyCode::Enter => Some(list::Key::Enter),
        _ => None,
    }
}

impl Reader {
    /// A key one of the lists under the prompt takes.
    pub(super) fn under(&mut self, key: &KeyEvent) -> Option<Vec<Input>> {
        (self.menu(key))
            .or_else(|| self.files_key(key))
            .or_else(|| self.recalled(key))
    }

    /// A key while the rewind list is open: it moves, picks or closes.
    pub(super) fn rewinding(key: &KeyEvent) -> Vec<Input> {
        let which = match key.code {
            KeyCode::Esc => Rewind::Close,
            _ => match listed(key) {
                Some(key) => Rewind::Key(key),
                None => return Vec::new(),
            },
        };
        vec![Input::Rewind(which)]
    }

    /// A key the command list takes: only while the prompt is one line that
    /// begins as a command does and Esc has not closed the list.
    pub(super) fn menu(&mut self, key: &KeyEvent) -> Option<Vec<Input>> {
        use writfold_harness_view::{
            effort, models,
            slash::{self, Key as Slash},
        };
        let text = self.draft.text();
        // A prompt that begins with a paste is a prompt, never a command.
        let begun = text.starts_with('/')
            && !self.draft.begins_with_paste()
            && !text.contains('\n')
            && slash::commandlike(text);
        if self.menu_closed || !begun {
            return None;
        }
        // At the list of models, and not at one model's efforts.
        if effort::listed(text)
            && key.modifiers == KeyModifiers::CONTROL
            && key.code == KeyCode::Char('s')
        {
            return Some(vec![Input::Menu(Slash::Allow)]);
        }
        match key.code {
            KeyCode::Esc => {
                self.menu_closed = true;
                Some(vec![Input::Menu(Slash::Esc)])
            }
            KeyCode::Tab => Some(vec![Input::Menu(Slash::Tab)]),
            // ← → are the slider's while it shows; letters stay text.
            KeyCode::Left | KeyCode::Right
                if key.modifiers.is_empty()
                    && (text.starts_with(effort::WORD) || text.starts_with(models::WORD)) =>
            {
                let which = match key.code {
                    KeyCode::Left => Slash::Lower,
                    _ => Slash::Higher,
                };
                Some(vec![Input::Menu(which)])
            }
            _ => {
                let key = listed(key)?;
                let mut out = vec![Input::Menu(Slash::List(key))];
                if key == list::Key::Enter {
                    self.draft.clear();
                    out.push(self.draft());
                }
                Some(out)
            }
        }
    }
}
