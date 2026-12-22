//! What the provider says of its models, from its own pages
//! (<https://developers.openai.com/api/docs/models>, read 22 December
//! 2026). A model that is not here has no window on screen: none is
//! guessed. OpenAI documents no other window for a ChatGPT plan.

/// A model and the tokens its context window holds.
const WINDOWS: [(&str, u64); 4] = [
    ("gpt-6.3-astra", 1_050_000),
    ("gpt-6.2-sol", 1_050_000),
    ("gpt-6.1-terra", 1_050_000),
    ("gpt-6-luna", 1_050_000),
];

/// The context window of `id`, in tokens.
pub fn window(id: &str) -> Option<u64> {
    let known = WINDOWS.iter().find(|(name, _)| *name == id);
    known.map(|(_, window)| *window)
}
