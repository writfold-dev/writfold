//! The rows that are not offered yet, and what the pages of Kimi and Z.ai
//! say of their Chat Completions, read on 23 December 2026 with no request
//! made to either. Compiled into tests only: #1122 and #1123 offer a row by
//! moving it beside [`super::OPENAI`] and into [`super::PROVIDERS`], once a
//! real key has answered every fact marked "to check"
//! (`scripts/qualify_provider.py`).
use super::{Kind, Provider, SignIn, models::Model, wire::Chat, wire::Wire};

const EFFORTS: &[&str] = &["low", "high", "max"];

const fn model(id: &'static str, window: u64, efforts: &'static [&'static str]) -> Model {
    Model {
        id,
        window: Some(window),
        efforts,
    }
}

/// Kimi Code's own page, <https://www.kimi.com/code/docs/en/kimi-code/models.html>.
/// Where the window depends on the plan, the smallest a plan that has the
/// model gets is taken.
const KIMI_MODELS: &[Model] = &[
    model("k3.2-flash", 1_048_576, EFFORTS),
    model("k3.1-pro", 262_144, EFFORTS),
    model("k3.1-pro-highspeed", 1_048_576, EFFORTS),
    model("k3", 262_144, EFFORTS),
    model("k3-256k", 262_144, EFFORTS),
    model("kimi-for-coding", 1_048_576, EFFORTS),
    model("kimi-for-coding-highspeed", 262_144, &[]),
];

/// Kimi Code on the international site. The coding address and
/// `KIMI_API_KEY` are its own page's
/// (<https://www.kimi.com/code/docs/en/third-party-tools/codex.html>); the
/// China address is a second place of the same sign-in, not qualified.
pub const KIMI_ROW: Provider = Provider {
    id: "kimi",
    name: "Kimi Code",
    env: "KIMI_API_KEY",
    base: "https://api.kimi.ai/coding/v1",
    base_var: "KIMI_BASE_URL",
    oauth: None,
    sign_ins: &[SignIn {
        kind: Kind::Key,
        name: "key",
        label: "Paste an API key",
        note: "your plan",
        page: None,
        places: &[],
        notice: None,
        said: None,
    }],
    scope_codes: &[],
    wire: Wire::Chat(&KIMI),
};

/// How Kimi speaks Chat Completions. Kimi Code has no page of its own for
/// these, so they are the platform's and each is to check at the coding
/// address:
///
/// - to check: `stream_options.include_usage` puts usage in the stream
///   (<https://platform.kimi.ai/docs/api/chat>);
/// - to check: `reasoning_content` is returned with its message
///   (<https://platform.kimi.ai/docs/guide/use-thinking-models>);
/// - to check: the effort is `reasoning_effort` (same page);
/// - to check: which 429s are short-term; `TPD` is a day's allowance
///   (<https://platform.kimi.ai/docs/api/errors>);
/// - to check: no `max_tokens` is needed (none is sent);
/// - to check: `GET {base}/models` lists the plan's models;
/// - to check: `GET {base}/usages`, which no page names, says what is left.
///   Its reader is written from what a real account answers, not before.
pub const KIMI: Chat = Chat {
    asks_usage: true,
    asks_tool_stream: false,
    asks_kept_thinking: false,
    returns_reasoning: true,
    models: KIMI_MODELS,
    passing: &["rate_limit_reached_error", "engine_overloaded_error"],
    used_up: &["TPD"],
};

const GLM: &[&str] = &["none", "minimal", "low", "medium", "high", "xhigh", "max"];

/// Z.ai. <https://docs.z.ai/guides/llm/glm-5.3> (the window of `glm-5.3`),
/// <https://docs.z.ai/api-reference/llm/chat-completion> (`tool_stream`,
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
    models: &[
        // No page read gives the other two's windows (to check, #1123).
        Model {
            id: "glm-5.4",
            window: None,
            efforts: GLM,
        },
        model("glm-5.3", 1_000_000, GLM),
        Model {
            id: "glm-5.3-flash",
            window: None,
            efforts: GLM,
        },
    ],
    passing: &["1302", "1305"],
    used_up: &[],
};
