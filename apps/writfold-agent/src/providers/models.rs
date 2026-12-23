//! What a provider says of its models, from its own pages. A model that is
//! not here has no window on screen and no list of efforts: none is guessed.
use super::{PROVIDERS, Provider, wire::Wire};
use writfold_harness_view::models::Known;

/// One model a provider's pages speak of.
#[derive(Clone, Copy, Debug)]
pub struct Model {
    pub id: &'static str,
    /// The tokens its context window holds, where a page says.
    pub window: Option<u64>,
    /// The efforts it takes; none where it has no such setting.
    pub efforts: &'static [&'static str],
}

const fn model(id: &'static str, window: u64, efforts: &'static [&'static str]) -> Model {
    Model {
        id,
        window: Some(window),
        efforts,
    }
}

const LOW_TO_MAX: &[&str] = &["low", "medium", "high", "xhigh", "max"];
const NONE_TO_MAX: &[&str] = &["none", "low", "medium", "high", "xhigh", "max"];

/// <https://developers.openai.com/api/docs/models>, read 22 December 2026.
/// OpenAI documents no other window for a ChatGPT plan.
pub const OPENAI: &[Model] = &[
    model("gpt-6.3-astra", 1_050_000, LOW_TO_MAX),
    model("gpt-6.2-sol", 1_050_000, LOW_TO_MAX),
    model("gpt-6.1-terra", 1_050_000, NONE_TO_MAX),
    model("gpt-6-luna", 1_050_000, NONE_TO_MAX),
];

/// The models of one row: its wire form says where they are.
fn of_row(row: &Provider) -> &'static [Model] {
    match row.wire {
        Wire::Responses => OPENAI,
        Wire::Chat(facts) => facts.models,
    }
}

/// The IDs of the offered providers' models.
pub fn ids() -> Vec<String> {
    (PROVIDERS.iter().flat_map(of_row))
        .map(|model| model.id.to_owned())
        .collect()
}

/// What `rows` say of `id`.
pub fn of(rows: &[Provider], id: &str) -> Known {
    let row = rows.iter().flat_map(of_row).find(|model| model.id == id);
    Known {
        id: id.to_owned(),
        window: row.and_then(|model| model.window),
        efforts: row.map_or(&[], |model| model.efforts),
    }
}

/// What is known of `id`: what `/model` and `spawn` read.
pub fn known(id: &str) -> Known {
    of(PROVIDERS, id)
}

/// The context window of `id`, in tokens.
pub fn window(id: &str) -> Option<u64> {
    known(id).window
}
