//! What differs between the wire forms, and between the providers that speak
//! one of them, as data. The adapter reads these and never a provider's name.
use super::models::Model;

/// The form of a provider's requests and streams.
#[derive(Clone, Copy, Debug)]
pub enum Wire {
    /// OpenAI's Responses.
    Responses,
    /// Chat Completions with a stream, with what this provider asks of it.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "no offered row speaks it until #1122")
    )]
    Chat(&'static Chat),
}

/// One provider's Chat Completions, each fact from its own pages.
#[derive(Debug)]
pub struct Chat {
    /// Usage is in the stream only when `stream_options.include_usage` asks.
    pub asks_usage: bool,
    /// A call's arguments are streamed only when `tool_stream` asks.
    pub asks_tool_stream: bool,
    /// Reasoning of earlier turns is cleared unless `thinking.clear_thinking`
    /// is false.
    pub asks_kept_thinking: bool,
    /// The `reasoning_content` of an answer goes back with it, in every
    /// request after it.
    pub returns_reasoning: bool,
    /// Its models. A model takes the `reasoning_effort` values its row
    /// names, and one that is not here takes none.
    pub models: &'static [Model],
    /// The `error.code` or `error.type` of a 429 that is documented to pass,
    /// and so may be asked again. Any other 429 is final.
    pub passing: &'static [&'static str],
    /// Words of such an error's message that say it is an allowance used up
    /// after all.
    pub used_up: &'static [&'static str],
}

impl Chat {
    pub fn efforts(&self, model: &str) -> &'static [&'static str] {
        let row = self.models.iter().find(|one| one.id == model);
        row.map_or(&[], |one| one.efforts)
    }

    /// Whether the body of a 429 says it passes by itself.
    pub fn passes(&self, body: &str) -> bool {
        let body = serde_json::from_str::<serde_json::Value>(body).unwrap_or_default();
        let error = &body["error"];
        let code = match &error["code"] {
            serde_json::Value::Number(code) => code.to_string(),
            code => code.as_str().unwrap_or_default().to_owned(),
        };
        let kind = error["type"].as_str().unwrap_or_default();
        let said = error["message"].as_str().unwrap_or_default();
        (self.passing.iter()).any(|one| *one == code || *one == kind)
            && !self.used_up.iter().any(|word| said.contains(word))
    }
}
