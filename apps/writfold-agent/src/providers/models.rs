//! What the provider says of its models, from its own pages
//! (<https://developers.openai.com/api/docs/models>, read 22 December
//! 2026). A model that is not here has no window on screen and no list of
//! efforts: none is guessed. OpenAI documents no other window for a
//! ChatGPT plan.
use writfold_harness_view::models::{Efforts, Known};

const LOW_TO_MAX: &[&str] = &["low", "medium", "high", "xhigh", "max"];
const NONE_TO_MAX: &[&str] = &["none", "low", "medium", "high", "xhigh", "max"];

/// A model, the tokens its context window holds and the efforts it takes.
const TABLE: [(&str, u64, &[&str]); 4] = [
    ("gpt-6.3-astra", 1_050_000, LOW_TO_MAX),
    ("gpt-6.2-sol", 1_050_000, LOW_TO_MAX),
    ("gpt-6.1-terra", 1_050_000, NONE_TO_MAX),
    ("gpt-6-luna", 1_050_000, NONE_TO_MAX),
];

/// The IDs of the table.
pub fn ids() -> Vec<String> {
    TABLE.iter().map(|(id, ..)| (*id).to_owned()).collect()
}

/// What is known of `id`.
pub fn known(id: &str) -> Known {
    let row = TABLE.iter().find(|(name, ..)| *name == id);
    Known {
        id: id.to_owned(),
        window: row.map(|(_, window, _)| *window),
        efforts: row.map_or(Efforts::Unknown, |(.., efforts)| Efforts::Takes(efforts)),
    }
}

/// The context window of `id`, in tokens.
pub fn window(id: &str) -> Option<u64> {
    known(id).window
}
