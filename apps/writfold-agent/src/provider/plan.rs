//! Requests that use the operator's ChatGPT plan (Sign in with ChatGPT for
//! open-source apps): the same Responses API with an access token, which
//! wants the tools in a namespace and answers with codes of its own.
use crate::auth::USAGE;
use serde_json::{Value, json};

/// The namespace the tools are grouped under.
const SPACE: &str = "writfold";

/// The tools as this route takes them: grouped.
pub fn tools(definitions: Vec<Value>) -> Vec<Value> {
    vec![json!({"type": "namespace", "name": SPACE,
        "description": "The session's tools: the work tree, the project's records, the operator and other agents.",
        "tools": definitions})]
}

/// Whether a request was built for this route.
pub fn is_grouped(request: &Value) -> bool {
    request["tools"][0]["type"] == "namespace"
}

/// An item of the conversation as this route takes it: a call names the
/// namespace its tool is in.
pub fn item(mut wire: Value) -> Value {
    if wire["type"] == "function_call" {
        wire["namespace"] = json!(SPACE);
    }
    wire
}

/// What the operator can do about a code the route answers with.
pub fn advice(code: &str) -> Option<String> {
    Some(match code {
        "subscription_sharing_usage_limit_exceeded" => {
            format!("{LIMIT}, or the one set for Writfold, is reached; see it at {USAGE}")
        }
        "subscription_sharing_user_not_eligible" => {
            "this ChatGPT account cannot use its plan here; /login with an API key instead".into()
        }
        "subscription_sharing_usage_unavailable" | "subscription_sharing_user_unavailable" => {
            "ChatGPT could not check your plan just now; try again shortly".into()
        }
        "subscription_sharing_invalid_user"
        | "chatpass_v2_scope_not_authorized"
        | "chatpass_v2_invalid_authorization_context" => {
            "ChatGPT did not accept this sign-in; /logout, then /login".into()
        }
        _ => return None,
    })
}

const LIMIT: &str = "your ChatGPT plan's limit";

/// The advice for `code` after the provider's own words, where it gave any
/// about the plan's limit: a time or an amount is only ever its to say.
pub fn told(code: &str, words: Option<&str>) -> Option<String> {
    let advice = advice(code)?;
    let words: String = (words.unwrap_or_default().chars()).take(200).collect();
    Some(match spent(code) && !words.is_empty() {
        true => format!("{words} · {advice}"),
        false => advice,
    })
}

/// Whether a failed request's reason, as [`told`] wrote it, is the plan's
/// limit.
pub fn over_limit(reason: &str) -> bool {
    reason.contains(LIMIT)
}

/// Whether a failure is about the plan's allowance: asking again cannot help.
pub fn spent(body: &str) -> bool {
    body.contains("subscription_sharing_usage_limit_exceeded")
}

/// The effort the catalog says a model takes when none is sent, by model.
pub fn levels(catalog: &Value) -> Vec<(String, String)> {
    (catalog["models"].as_array().into_iter().flatten())
        .filter_map(|model| {
            let slug = model["slug"].as_str()?.to_owned();
            let level = model["default_reasoning_level"].as_str()?.to_owned();
            Some((slug, level))
        })
        .collect()
}

/// The models a plan offers, from the account's catalog.
pub fn offered(catalog: &Value) -> Vec<String> {
    (catalog["models"].as_array().into_iter().flatten())
        .filter(|model| model["visibility"] == "list")
        .filter_map(|model| model["slug"].as_str().map(str::to_owned))
        .collect()
}
