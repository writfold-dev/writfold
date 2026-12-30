//! Call-answer and note helpers on one agent's conversation (`One`).
use super::super::pictures::HeldPic;
use super::super::withhold::TextMeta;
use super::{INTERRUPTED, Item, One, call_label};
use writfold_harness::id::CallId;

impl One {
    pub(super) fn push_note(&mut self, label: String, text: String) {
        self.note_seq = self.note_seq.saturating_add(1);
        let meta = TextMeta::new(format!("note:{}", self.note_seq), label, None);
        self.items.push(Item::User { text, meta });
    }

    /// The answer to the call being awaited. One `close` answered already
    /// takes it in place of our words: a call has one output. With neither
    /// (a late result after an interrupt) it is only context.
    pub(super) fn answer(
        &mut self,
        call: Option<CallId>,
        text: String,
        pictures: Vec<HeldPic>,
        source: Option<&str>,
    ) {
        if let Some(id) = self.awaiting.pop_front() {
            let label = call_label(&self.items, &id, call, source);
            let meta = match call {
                Some(c) => TextMeta::new(format!("call:{}", c.0), label, Some(c)),
                None => TextMeta::accepted(format!("closed:{id}"), label),
            };
            self.items.push(Item::Output {
                id,
                text,
                pictures,
                meta,
            });
            return;
        }
        let closed = self.closed.pop_front();
        let label = closed
            .as_deref()
            .map(|id| call_label(&self.items, id, call, source));
        let written = closed.and_then(|closed| {
            (self.items.iter_mut().rev()).find_map(|item| match item {
                Item::Output {
                    id,
                    text,
                    pictures: pics,
                    meta,
                } if *id == closed => Some((text, pics, meta)),
                _ => None,
            })
        });
        match written {
            Some((written_text, written_pics, written_meta)) => {
                *written_text = text;
                *written_pics = pictures;
                if let Some(c) = call {
                    *written_meta = TextMeta::new(
                        format!("call:{}", c.0),
                        label.unwrap_or_else(|| format!("call #{}", c.0)),
                        Some(c),
                    );
                }
            }
            None => {
                let late_label = call.map_or_else(
                    || "late result".to_owned(),
                    |c| format!("late result #{}", c.0),
                );
                self.push_note(late_label, format!("[late result] {text}"));
            }
        }
    }

    /// The engine's row for a call with no result.
    pub(super) fn interrupted(&mut self) {
        if self.awaiting.is_empty() {
            // Closed already, in these words.
            self.closed.pop_front();
        } else {
            self.answer(None, INTERRUPTED.to_owned(), Vec::new(), None);
        }
    }

    pub(super) fn close(&mut self, text: &str) {
        while let Some(id) = self.awaiting.pop_front() {
            self.closed.push_back(id.clone());
            let meta = TextMeta::accepted(format!("closed:{id}"), format!("call {id}"));
            self.items.push(Item::Output {
                id,
                text: text.to_owned(),
                pictures: Vec::new(),
                meta,
            });
        }
    }
}
