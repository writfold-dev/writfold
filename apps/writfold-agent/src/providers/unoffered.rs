//! What the pages of Kimi and Z.ai say of their Chat Completions, read on
//! 23 December 2026, with no request made to either. Compiled into tests
//! only: #1122 and #1123 offer a row once a real key has qualified it.
use super::wire::Chat;

/// Kimi, the international site. <https://platform.kimi.ai/docs/api/chat>
/// (`include_usage`, `reasoning_content`),
/// <https://platform.kimi.ai/docs/guide/use-thinking-models> (the whole
/// assistant message goes back; `low`, `high` and `max` for the two models
/// named there), <https://platform.kimi.ai/docs/api/errors> (which 429s are
/// short-term; a daily token limit, `TPD`, lasts until the next day). Those
/// are the platform's pages; Kimi Code has none of its own for these, so
/// #1122 checks each against the coding address.
pub const KIMI: Chat = Chat {
    asks_usage: true,
    asks_tool_stream: false,
    asks_kept_thinking: false,
    returns_reasoning: true,
    efforts: &[
        ("k3", &["low", "high", "max"]),
        ("k3.1-pro", &["low", "high", "max"]),
    ],
    passing: &["rate_limit_reached_error", "engine_overloaded_error"],
    used_up: &["TPD"],
};

const GLM: &[&str] = &["none", "minimal", "low", "medium", "high", "xhigh", "max"];

/// Z.ai. <https://docs.z.ai/api-reference/llm/chat-completion> (`tool_stream`,
/// `reasoning_effort`, `clear_thinking`; no `stream_options`),
/// <https://docs.z.ai/guides/capabilities/thinking-mode> (reasoning is
/// returned unchanged with the tool results),
/// <https://docs.z.ai/api-reference/api-code> (1302 is a rate limit for
/// requests, 1305 an overload; 1308, 1310 and 1316 to 1321 are allowances).
pub const ZAI: Chat = Chat {
    asks_usage: false,
    asks_tool_stream: true,
    asks_kept_thinking: true,
    returns_reasoning: true,
    efforts: &[("glm-5.4", GLM), ("glm-5.3", GLM), ("glm-5.3-flash", GLM)],
    passing: &["1302", "1305"],
    used_up: &[],
};
