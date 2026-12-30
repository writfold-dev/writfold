//! One item of a conversation, in the provider's input format (`history`).
use super::super::pictures::{HeldPic, encode_turn_content, item_size};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use writfold_core::native::{compact, picture::Takes};
use writfold_harness::profile::Rows;

/// One item of a conversation, in the provider's input format.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Item {
    /// What the operator asked: kept verbatim through a cut (#457).
    Prompt(String),
    /// The harness's own words: notes and mail.
    User(String),
    /// A picked file attached with a prompt, with optional pictures beside text.
    Attached {
        text: String,
        pictures: Vec<HeldPic>,
    },
    /// What a cut left in place of what it dropped: its marker, or the
    /// model's summary, which is not evidence (#854).
    Left(String),
    Said(String),
    /// One of a profile's starting rows, held as the profile's own shared
    /// bytes: every child of the profile sends the same ones (#532).
    Start(Rows, usize),
    Call {
        id: String,
        name: String,
        arguments: String,
    },
    Output {
        id: String,
        text: String,
        pictures: Vec<HeldPic>,
    },
}

impl Item {
    /// What the kernel reads of an item: its kind.
    pub fn kind(&self) -> compact::Item {
        match self {
            Item::Prompt(_) => compact::Item::Prompt,
            Item::User(_)
            | Item::Attached { .. }
            | Item::Left(_)
            | Item::Said(_)
            | Item::Start(..) => compact::Item::Said,
            Item::Call { .. } => compact::Item::Call,
            Item::Output { .. } => compact::Item::Output,
        }
    }

    /// Its characters, the unit the room is counted in (using default picture weight).
    #[cfg(test)]
    pub fn size(&self) -> usize {
        self.size_with(crate::providers::models::DEFAULT_IMAGE_TOKENS)
    }

    /// Its characters, counting held pictures at `image_tokens` each via
    /// `native::picture::size`.
    pub fn size_with(&self, image_tokens: u64) -> usize {
        match self {
            Item::Prompt(text) | Item::User(text) | Item::Left(text) | Item::Said(text) => {
                text.len()
            }
            Item::Attached { text, pictures } => item_size(text.len(), pictures, image_tokens),
            Item::Start(rows, at) => rows
                .get(*at)
                .map_or(0, |(source, text)| source.len() + text.len() + "[] ".len()),
            Item::Call {
                arguments, name, ..
            } => arguments.len() + name.len(),
            Item::Output { text, pictures, .. } => item_size(text.len(), pictures, image_tokens),
        }
    }

    /// Whether a cut takes it away for good: not the operator's prompts,
    /// nor what an earlier cut left.
    pub(super) fn goes(&self) -> bool {
        !matches!(self, Item::Prompt(_) | Item::Left(_))
    }

    #[cfg(test)]
    pub fn wire(&self) -> Value {
        self.wire_with(Takes::Unstated, &BTreeMap::new())
    }

    pub fn wire_with(&self, takes: Takes, bytes: &BTreeMap<String, Vec<u8>>) -> Value {
        match self {
            Item::Prompt(text) | Item::User(text) | Item::Left(text) => {
                json!({"role": "user", "content": text})
            }
            Item::Attached { text, pictures } => {
                let content = encode_turn_content(text, pictures, takes, bytes);
                json!({"role": "user", "content": content})
            }
            Item::Start(rows, at) => {
                let (source, text) = rows.get(*at).cloned().unwrap_or_default();
                json!({"role": "user", "content": format!("[{source}] {text}")})
            }
            Item::Said(text) => json!({"type": "message", "role": "assistant",
                "content": [{"type": "output_text", "text": text}]}),
            Item::Call {
                id,
                name,
                arguments,
            } => json!({"type": "function_call", "call_id": id, "name": name,
                        "arguments": arguments}),
            Item::Output { id, text, pictures } => {
                let output = encode_turn_content(text, pictures, takes, bytes);
                json!({"type": "function_call_output", "call_id": id, "output": output})
            }
        }
    }
}
