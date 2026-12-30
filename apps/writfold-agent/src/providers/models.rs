//! What the provider says of its models, from its own pages
//! (<https://developers.openai.com/api/docs/models>, read 22 December
//! 2026). A model that is not here has no window on screen and no list of
//! efforts: none is guessed. OpenAI documents no other window for a
//! ChatGPT plan.
use writfold_core::native::picture::Takes;
use writfold_harness_view::models::{Efforts, Known};

const LOW_TO_MAX: &[&str] = &["low", "medium", "high", "xhigh", "max"];
const NONE_TO_MAX: &[&str] = &["none", "low", "medium", "high", "xhigh", "max"];

/// Default stated token ceiling for a picture when a model takes images (#1577).
pub const DEFAULT_IMAGE_TOKENS: u64 = 4_096;

type Row = (
    &'static str,
    u64,
    &'static [&'static str],
    Takes,
    Option<u64>,
);

/// A model, its context window in tokens, its efforts, whether it takes
/// images, and its stated token ceiling for one picture.
const TABLE: [Row; 4] = [
    (
        "gpt-6.3-astra",
        1_050_000,
        LOW_TO_MAX,
        Takes::Yes,
        Some(DEFAULT_IMAGE_TOKENS),
    ),
    (
        "gpt-6.2-sol",
        1_050_000,
        LOW_TO_MAX,
        Takes::Yes,
        Some(DEFAULT_IMAGE_TOKENS),
    ),
    (
        "gpt-6.1-terra",
        1_050_000,
        NONE_TO_MAX,
        Takes::Yes,
        Some(DEFAULT_IMAGE_TOKENS),
    ),
    (
        "gpt-6-luna",
        1_050_000,
        NONE_TO_MAX,
        Takes::Yes,
        Some(DEFAULT_IMAGE_TOKENS),
    ),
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
        window: row.map(|(_, window, ..)| *window),
        efforts: row.map_or(Efforts::Unknown, |(_, _, efforts, ..)| {
            Efforts::Takes(efforts)
        }),
        images: row.map_or(Takes::Unstated, |(_, _, _, images, _)| *images),
        image_tokens: row.and_then(|(.., tokens)| *tokens),
    }
}

/// Whether `id` takes images (`Takes::Unstated` when not in the table).
pub fn takes(id: &str) -> Takes {
    known(id).images
}

/// Stated token ceiling for one picture on `id` (defaults to 4,096).
pub fn image_tokens(id: &str) -> u64 {
    known(id).image_tokens.unwrap_or(DEFAULT_IMAGE_TOKENS)
}

/// The context window of `id`, in tokens.
pub fn window(id: &str) -> Option<u64> {
    known(id).window
}
