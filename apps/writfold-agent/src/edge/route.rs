//! Owner-thread terminal event routing into the proved screen owner and
//! decoder (#1796).
use super::{
    Input, Key, KeyCode, KeyEvent, KeyEventKind, MouseButton, MouseEventKind, Page, Reader, ctrl,
    owner::{Route, ScreenOwner},
    pasted,
    pick::{self, Local},
    words,
};
use std::time::Instant;
use writfold_harness_view::picker::Mode;

impl Reader {
    fn screens(&self, local: &Local) -> bool {
        let opened = self.paging || self.pick.mode == Mode::Open;
        opened || local.login != 0 || local.screen
    }

    fn covered(&self, key: &KeyEvent, local: &Local) -> bool {
        self.screens(local) || (ctrl(key, 'c') && local.picked)
    }

    fn for_the_box(
        &mut self,
        event: &Key,
        (came_ms, read_ms): (u64, u64),
        local: &mut Local,
        owner: &mut ScreenOwner,
    ) -> Option<Vec<Input>> {
        let key = match event {
            Key::Key(key) if key.kind != KeyEventKind::Release => *key,
            Key::Paste(_) => {
                if !self.screens(local) {
                    owner.sync_prompt(true, self.list_open(local), Some(read_ms));
                }
                return None;
            }
            _ => return None,
        };
        let covered = self.covered(&key, local);
        let in_list = self.list_open(local);
        let enters = in_list
            || (key.code == KeyCode::Down
                && key.modifiers.is_empty()
                && self.pick.mode == Mode::Off
                && !self.mailing
                && self.draft.on_last_row()
                && local.rows);
        let closes = in_list
            && ((key.code == KeyCode::Esc && !(self.mailing && self.mail.pastes().at.is_some()))
                || ctrl(&key, 'c')
                || (self.pick.mode == Mode::List
                    && !self.mailing
                    && !self.confirming
                    && key.code == KeyCode::Char('q')));
        match owner.on_key(
            &key,
            (came_ms, read_ms),
            covered,
            (enters && !closes, closes),
        ) {
            Route::Prompt => None,
            Route::Dropped => {
                let say =
                    (!self.draft.text().is_empty()).then_some(Input::File(words::Said::Doubled));
                Some(say.into_iter().collect())
            }
            Route::Taken => {
                self.close_picker();
                local.rewinding = false;
                Some(vec![Input::Keyboard])
            }
            Route::Given => Some(vec![Input::Keyboard]),
            Route::Late => Some(vec![Input::File(words::Said::Late)]),
            Route::Box(_) if ctrl(&key, 'o') => {
                self.paging = true;
                Some(vec![Input::Page(Page::Open)])
            }
            Route::Box(front) => {
                let key = pick::decide(&key, local.typing);
                Some(key.map(|key| Input::Box(front, key)).into_iter().collect())
            }
        }
    }

    /// Decode one stamped terminal event synchronously on the owner thread.
    pub fn take(
        &mut self,
        event: Key,
        (came_ms, read_ms, at): (u64, u64, Instant),
        local: &mut Local,
        owner: &mut ScreenOwner,
    ) -> Vec<Input> {
        let mut out = self.event(event, (came_ms, read_ms, at), local, owner);
        self.say_word(local, &mut out);
        let removed = self
            .mail
            .take_removed()
            .or_else(|| self.draft.take_removed());
        out.extend(removed.map(|number| Input::File(words::Said::Removed(number))));
        owner.sync_prompt(self.draft_non_empty(), self.list_open(local), None);
        out
    }

    fn event(
        &mut self,
        event: Key,
        (came_ms, read_ms, at): (u64, u64, Instant),
        local: &mut Local,
        owner: &mut ScreenOwner,
    ) -> Vec<Input> {
        if self.drops(&event) {
            return vec![Input::Unpick];
        }
        if self.hushed(&event, read_ms, owner) {
            return Vec::new();
        }
        if let Some(inputs) = self.for_the_box(&event, (came_ms, read_ms), local, owner) {
            return inputs;
        }
        if local.screen {
            return self.under_screen(event, (came_ms, at), local, owner);
        }
        match event {
            Key::Key(key) if key.kind != KeyEventKind::Release => self.key(key, local),
            Key::Paste(text) if local.login == 2 => {
                let key = crate::editor::clean(&text.replace(['\r', '\n'], ""));
                self.secret.bring_back(&key);
                vec![Input::Masked(self.secret.text().chars().count())]
            }
            Key::Paste(_) if local.login != 0 => Vec::new(),
            Key::Paste(text) if self.mailing => {
                let put = self.mail.paste(&text);
                let folded = put.ok().and_then(|put| put.folded);
                let mut out = pasted(put.map(|put| put.unseen), text.len(), self.mail_draft());
                out.extend(folded.map(|size| Input::File(words::Said::Folded(size))));
                out
            }
            Key::Paste(text) if !self.paging => {
                let put = self.draft.paste(&text);
                let folded = put.ok().and_then(|put| put.folded);
                let secret = put.is_ok().then(|| {
                    let normalized = text
                        .trim_start_matches('\u{FEFF}')
                        .replace("\r\n", "\n")
                        .replace('\r', "\n");
                    crate::recall::secret_line(&normalized)
                });
                let secret_line = secret.flatten();
                let secret_num = folded
                    .filter(|_| secret_line.is_some())
                    .and_then(|_| crate::editor::last_paste_number(&self.draft));
                if let Some(num) = secret_num {
                    crate::editor::mark_paste_secret(&mut self.draft, num);
                }
                let mut out = pasted(put.map(|put| put.unseen), text.len(), self.draft(local));
                out.extend(folded.map(|size| Input::File(words::Said::Folded(size))));
                if let Some(line) = secret_line {
                    out.push(Input::File(words::Said::Secret {
                        number: secret_num,
                        line,
                    }));
                }
                out
            }
            Key::Resize(..) => vec![Input::Resize],
            Key::Mouse(mouse) if mouse.kind == MouseEventKind::Down(MouseButton::Left) => {
                vec![Input::Click {
                    column: mouse.column,
                    row: mouse.row,
                    at,
                    came_ms,
                }]
            }
            Key::Mouse(mouse) => self.mouse(mouse, local, owner),
            _ => Vec::new(),
        }
    }
}

/// The mail message as sent, resetting the mail draft (#1804).
pub fn take_mail_sent(reader: &mut Reader) -> Option<String> {
    let text = reader.mail.sent().0.to_owned();
    reader.mail = crate::editor::Draft::default();
    (!text.trim().is_empty()).then_some(text)
}

/// Restore a prompt with its paste blocks (folded) into the reader's draft (#1466).
pub fn put_in_with_blocks(
    reader: &mut Reader,
    text: &str,
    blocks: &[writfold_harness::event::PasteBlock],
    local: &Local,
) {
    if blocks.is_empty() {
        reader.put_in(text, local);
    } else {
        crate::editor::bring_back_with_blocks(&mut reader.draft, text, blocks);
        reader.menu_closed = false;
    }
}

/// Open the pager on the reader side, optionally starting in search-typing mode (#1802).
pub fn open_pager_mode(reader: &mut Reader, searching: bool) {
    reader.paging = true;
    reader.paging_search = searching;
}

/// The reader's current prompt pastes view (for syncing surface after rewind/take-back, #1466).
pub fn reader_pastes(reader: &Reader) -> crate::editor::Pastes {
    reader.draft.pastes()
}
