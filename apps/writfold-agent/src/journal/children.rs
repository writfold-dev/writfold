//! What the host told of children's models, as a journal line (#975).
use serde_json::{Value, json};
use writfold_harness::{
    children::{Listed, Takes, Told},
    event::ModelChoice,
};

fn listed(list: &[Listed]) -> Value {
    let row = |one: &Listed| json!({"id": one.id, "efforts": one.efforts, "note": one.note});
    list.iter().map(row).collect()
}

/// What the host told, as a session journals it.
pub(super) fn encode(told: &Told) -> Value {
    let takes = |one: &Takes| json!([one.id, one.efforts]);
    let names = |(id, name): &(String, String)| json!([id, name]);
    json!({
        "session": {"id": told.session.id, "effort": told.session.effort},
        "operator": listed(&told.operator),
        "project": told.project.as_deref().map(listed),
        "strict": told.strict,
        "takes": told.takes.iter().map(takes).collect::<Vec<_>>(),
        "providers": told.providers,
        "provider_names": told.provider_names.iter().map(names).collect::<Vec<_>>(),
    })
}

fn text(v: &Value) -> Result<String, String> {
    let text = v.as_str().ok_or("children: not text")?;
    Ok(text.to_owned())
}

fn list(v: &Value) -> Result<&Vec<Value>, String> {
    v.as_array()
        .ok_or_else(|| "children: not a list".to_owned())
}

fn words(v: &Value) -> Result<Vec<String>, String> {
    list(v)?.iter().map(text).collect()
}

fn rows(v: &Value) -> Result<Vec<Listed>, String> {
    let row = |one: &Value| {
        Ok(Listed {
            id: text(&one["id"])?,
            efforts: match &one["efforts"] {
                Value::Null => None,
                said => Some(words(said)?),
            },
            note: one["note"].as_str().map(str::to_owned),
        })
    };
    list(v)?.iter().map(row).collect()
}

pub(super) fn decode(v: &Value) -> Result<Told, String> {
    let takes = |one: &Value| {
        Ok::<_, String>(Takes {
            id: text(&one[0])?,
            efforts: words(&one[1])?,
        })
    };
    Ok(Told {
        session: ModelChoice {
            id: text(&v["session"]["id"])?,
            effort: v["session"]["effort"].as_str().map(str::to_owned),
        },
        operator: rows(&v["operator"])?,
        project: match &v["project"] {
            Value::Null => None,
            said => Some(rows(said)?),
        },
        strict: v["strict"].as_bool().ok_or("children: no strict")?,
        takes: list(&v["takes"])?
            .iter()
            .map(takes)
            .collect::<Result<_, _>>()?,
        providers: match &v["providers"] {
            Value::Null => Vec::new(),
            said => words(said)?,
        },
        provider_names: match &v["provider_names"] {
            Value::Null => Vec::new(),
            said => list(said)?
                .iter()
                .map(|pair| Ok::<_, String>((text(&pair[0])?, text(&pair[1])?)))
                .collect::<Result<_, _>>()?,
        },
    })
}
