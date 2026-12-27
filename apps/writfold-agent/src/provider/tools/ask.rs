//! The `ask` tool's arguments (#549): a question, its options, whether
//! several may be picked and whether the operator may type. Read here into
//! the form the engine takes (`Question::encode`); whether the shape is
//! within bounds is the engine's to say, with the proved kernel.
use serde_json::{Value, json};
use writfold_harness::question::Question;

/// The tool as the provider is told of it.
pub(super) fn definition() -> Value {
    let text = |about: &str| json!({"type": "string", "description": about});
    super::function(
        "ask",
        "Put one question to the operator, who answers with a choice or, if `typed`, in words. Two to four options, each with a short distinct label and a line saying what it means. Use it when only the operator can decide; it is not for confirming your own work. The answer is the result. If the operator dismisses it, decide yourself.",
        &json!({"question": text("the question, at most 300 characters"),
                "options": {"type": "array", "description": "two to four options",
                            "items": {"type": "object",
                                      "properties": {"label": text("the choice, at most 60 characters, distinct"),
                                                     "says": text("what it means, at most 160 characters")},
                                      "required": ["label", "says"],
                                      "additionalProperties": false}},
                "many": {"type": "boolean", "description": "the operator may pick several; default false"},
                "typed": {"type": "boolean", "description": "the operator may type an answer instead; default true"}}),
        &["question", "options"],
    )
}

/// The same tool while the session holds a goal.
pub(super) fn claimable(definition: &mut Value) {
    definition["parameters"]["properties"]["goal"] = json!({"type": "boolean",
        "description": "true when you say the operator's goal is reached: `question` is why, and the operator answers yes or no. Leave `options` empty; the host gives them."});
}

/// A text that carries no separator of the call's arguments.
fn clean(value: &Value, what: &str) -> Result<String, String> {
    let text = value
        .as_str()
        .ok_or_else(|| format!("ask: {what} is missing or not a string"))?;
    if text.contains(['\u{1e}', '\u{1f}']) {
        return Err(format!("ask: {what} holds a control character"));
    }
    Ok(text.to_owned())
}

fn flag(value: &Value, key: &str, default: bool) -> Result<bool, String> {
    match value.get(key) {
        None => Ok(default),
        Some(item) => item
            .as_bool()
            .ok_or_else(|| format!("ask: {key:?} is not a boolean")),
    }
}

/// The subject (the question) and arguments of an `ask` call.
pub(super) fn decode(value: &Value) -> Result<(String, String), String> {
    // The model's claim of the goal (#1600): the question is its reason and
    // the options are the host's, never its own.
    if flag(value, "goal", false)? {
        let question = crate::goal::claim(&clean(&value["question"], "the question")?);
        return Ok((question.text.clone(), question.encode()));
    }
    let listed = value["options"]
        .as_array()
        .ok_or("ask: \"options\" is missing or not a list")?;
    let mut options = Vec::new();
    for item in listed {
        let given = item.as_object().ok_or("ask: an option is not an object")?;
        if let Some(extra) = given
            .keys()
            .find(|key| !["label", "says"].contains(&key.as_str()))
        {
            return Err(format!("ask: unknown option field {extra:?}"));
        }
        options.push((
            clean(&item["label"], "a label")?,
            clean(&item["says"], "a line")?,
        ));
    }
    let question = Question {
        text: clean(&value["question"], "the question")?,
        options,
        many: flag(value, "many", false)?,
        typed: flag(value, "typed", true)?,
        grant: false,
        claim: false,
    };
    Ok((question.text.clone(), question.encode()))
}
