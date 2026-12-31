//! What each provider says of its models, from its own pages (OpenAI,
//! Kimi Code, Z.ai GLM; read 22–23 December 2026). A model that is not here
//! has no window on screen and no list of efforts: none is guessed.
use writfold_core::native::picture::Takes;
use writfold_harness_view::models::{Efforts, Known};

const LOW_TO_MAX: &[&str] = &["low", "medium", "high", "xhigh", "max"];
const NONE_TO_MAX: &[&str] = &["none", "low", "medium", "high", "xhigh", "max"];
const LOW_TO_HIGH: &[&str] = &["low", "medium", "high"];
const THINKING_SWITCH: &[&str] = &["none", "high"];
const NO_EFFORT: &[&str] = &[];

/// Default stated token ceiling for a picture when a model takes images (#1577).
pub const DEFAULT_IMAGE_TOKENS: u64 = 4_096;

/// How a model's effort word is encoded on the wire.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EffortWire {
    /// OpenAI Responses API: `"reasoning": {"effort": word}`.
    Responses,
    /// Chat Completions API: `"reasoning_effort": word`.
    ReasoningEffort,
    /// Chat Completions API thinking switch: `"thinking": {"type": "disabled" | "enabled"}`.
    ThinkingSwitch,
}

/// One row of the known-model table.
#[derive(Clone, Copy, Debug)]
pub struct ModelRow {
    pub provider: &'static str,
    pub id: &'static str,
    pub window: u64,
    pub efforts: &'static [&'static str],
    pub effort_wire: EffortWire,
    pub images: Takes,
    pub tools: bool,
    pub cache: bool,
    pub image_tokens: Option<u64>,
}

const fn row(
    provider: &'static str,
    id: &'static str,
    window: u64,
    efforts: &'static [&'static str],
    effort_wire: EffortWire,
    images: Takes,
    (tools, cache): (bool, bool),
) -> ModelRow {
    let image_tokens = match images {
        Takes::Yes => Some(DEFAULT_IMAGE_TOKENS),
        Takes::No | Takes::Unstated => None,
    };
    ModelRow {
        provider,
        id,
        window,
        efforts,
        effort_wire,
        images,
        tools,
        cache,
        image_tokens,
    }
}

/// Known models across OpenAI, Kimi Code (#1122), and Z.ai GLM (#1123).
pub const TABLE: [ModelRow; 14] = [
    // OpenAI
    row(
        "openai",
        "gpt-6.3-astra",
        1_050_000,
        LOW_TO_MAX,
        EffortWire::Responses,
        Takes::Yes,
        (true, true),
    ),
    row(
        "openai",
        "gpt-6.2-sol",
        1_050_000,
        LOW_TO_MAX,
        EffortWire::Responses,
        Takes::Yes,
        (true, true),
    ),
    row(
        "openai",
        "gpt-6.1-terra",
        1_050_000,
        NONE_TO_MAX,
        EffortWire::Responses,
        Takes::Yes,
        (true, true),
    ),
    row(
        "openai",
        "gpt-6-luna",
        1_050_000,
        NONE_TO_MAX,
        EffortWire::Responses,
        Takes::Yes,
        (true, true),
    ),
    // Kimi Code (#1122)
    row(
        "kimi",
        "k3.2-flash",
        256_000,
        NO_EFFORT,
        EffortWire::ReasoningEffort,
        Takes::Unstated,
        (true, false),
    ),
    row(
        "kimi",
        "k3.1-pro",
        256_000,
        LOW_TO_HIGH,
        EffortWire::ReasoningEffort,
        Takes::Yes,
        (true, false),
    ),
    row(
        "kimi",
        "k3.1-pro-highspeed",
        256_000,
        LOW_TO_HIGH,
        EffortWire::ReasoningEffort,
        Takes::Yes,
        (true, false),
    ),
    row(
        "kimi",
        "k3",
        128_000,
        NO_EFFORT,
        EffortWire::ReasoningEffort,
        Takes::Unstated,
        (true, false),
    ),
    row(
        "kimi",
        "k3-256k",
        256_000,
        NO_EFFORT,
        EffortWire::ReasoningEffort,
        Takes::Unstated,
        (true, false),
    ),
    row(
        "kimi",
        "kimi-for-coding",
        256_000,
        THINKING_SWITCH,
        EffortWire::ThinkingSwitch,
        Takes::Yes,
        (true, true),
    ),
    row(
        "kimi",
        "kimi-for-coding-highspeed",
        256_000,
        THINKING_SWITCH,
        EffortWire::ThinkingSwitch,
        Takes::Yes,
        (true, true),
    ),
    // Z.ai (GLM) (#1123)
    row(
        "zai",
        "glm-5.4",
        128_000,
        THINKING_SWITCH,
        EffortWire::ThinkingSwitch,
        Takes::Yes,
        (true, true),
    ),
    row(
        "zai",
        "glm-5.3",
        128_000,
        THINKING_SWITCH,
        EffortWire::ThinkingSwitch,
        Takes::Yes,
        (true, true),
    ),
    row(
        "zai",
        "glm-5.3-flash",
        128_000,
        NO_EFFORT,
        EffortWire::ThinkingSwitch,
        Takes::Unstated,
        (true, false),
    ),
];

/// Look up a table row by bare or `provider/id` name.
pub fn lookup(id: &str) -> Option<&'static ModelRow> {
    let wire = super::wire(id);
    TABLE.iter().find(|row| row.id == wire)
}

/// The IDs of the default provider (`openai`) in the table.
pub fn ids() -> Vec<String> {
    ids_for(super::OPENAI.id)
}

/// The known model IDs for a specific provider (`openai`, `kimi`, `zai`).
pub fn ids_for(provider: &str) -> Vec<String> {
    TABLE
        .iter()
        .filter(|row| row.provider == provider)
        .map(|row| row.id.to_owned())
        .collect()
}

/// What is known of `id`. Unknown models have `None` window, `Efforts::Unknown`,
/// and `Takes::Unstated` (shown as `·`, never guessed).
pub fn known(id: &str) -> Known {
    let row = lookup(id);
    Known {
        id: id.to_owned(),
        provider: row.map_or_else(String::new, |r| r.provider.to_owned()),
        window: row.map(|row| row.window),
        efforts: row.map_or(Efforts::Unknown, |row| Efforts::Takes(row.efforts)),
        images: row.map_or(Takes::Unstated, |row| row.images),
        image_tokens: row.and_then(|row| row.image_tokens),
        tools: row.is_some_and(|row| row.tools),
        cache: row.is_some_and(|row| row.cache),
        note: None,
    }
}

/// What is known of `id` under `provider` (used by grouped `/model` so even
/// unlisted provider models carry their group's provider id).
pub fn known_for(provider: &str, id: &str) -> Known {
    let mut k = known(id);
    k.provider = provider.to_owned();
    k
}

/// How effort is encoded on the wire for `id`.
pub fn effort_wire(id: &str) -> EffortWire {
    lookup(id).map_or(EffortWire::ReasoningEffort, |row| row.effort_wire)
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
